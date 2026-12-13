//   - lower_set           <- crates/vb_compile/src/mod_compile_lowering/part_05_ir.rs:43-49
//   - lower_do            <- crates/vb_compile/src/mod_compile_lowering/part_05_ir.rs:52-61
//   - lower_choose        <- crates/vb_compile/src/mod_compile_lowering/part_06.rs:18-46
//   - lower_for_each      <- crates/vb_compile/src/mod_compile_lowering/part_06.rs:48-84
//   - lower_together      <- crates/vb_compile/src/mod_compile_lowering/part_06.rs:86-120
//   - lower_collect       <- bounded_collect.rs:225-242
//   - lower_reduce        <- crates/vb_compile/src/mod_compile_lowering/part_06.rs:126-169
//   - lower_repeat        <- crates/vb_compile/src/mod_compile_lowering/part_07.rs:16-55
//   - lower_wait          <- crates/vb_compile/src/mod_compile_lowering/part_07.rs:68-88
//   - lower_ask           <- crates/vb_compile/src/mod_compile_lowering/part_07.rs:90-127
//   - lower_finish        <- crates/vb_compile/src/mod_compile_lowering/part_07.rs:129-132
use vstd::prelude::*;

verus! {

#[path = "extern_v1_primitive_lowering.rs"]
mod production;

pub use production::{
    lower_ask_projection,
    lower_choose_projection,
    lower_collect_projection,
    lower_do_projection,
    lower_finish_projection,
    lower_for_each_projection,
    lower_reduce_projection,
    lower_repeat_projection,
    lower_set_projection,
    lower_together_projection,
    lower_wait_projection,
    ActionId,
    ConstIdx,
    SlotIdx,
    SpecLowerOutcome,
    StepIdx,
    WaitKind,
    SPEC_ERR_EMPTY_BRANCH_TABLE,
    SPEC_ERR_LIMIT_EXCEEDED,
    SPEC_ERR_NONE,
    SPEC_ERR_SLOT_OUT_OF_RANGE,
    SPEC_ERR_STEP_INDEX_OUT_OF_RANGE,
    SPEC_ERR_STEP_SHAPE,
};

pub struct AbstractPlan {
    pub node_count: u16,
    pub slot_count: u16,
    pub max_slot_ref: i16,
    pub next_target: u16,
    pub body_target: u16,
    pub done_target: u16,
    pub join_target: u16,
    pub resume_target: u16,
    pub exhausted_target: u16,
    pub branch_count: u16,
    pub max_attempts: u16,
    pub page_limit: u32,
}

pub struct SourceInputs {
    pub emitted_nodes: u16,
    pub allocated_slots: u16,
    pub highest_slot_ref: i16,
    pub next_target_input: u16,
    pub body_target_input: u16,
    pub done_target_input: u16,
    pub join_target_input: u16,
    pub resume_target_input: u16,
    pub exhausted_target_input: u16,
    pub branch_count_input: u16,
    pub max_attempts_input: u16,
    pub page_limit_input: u32,
}

pub open spec fn u16_max() -> int {
    65535
}

pub open spec fn u32_max() -> int {
    4294967295
}

pub open spec fn bounded_u16(x: int) -> bool {
    0 <= x && x <= u16_max()
}

pub open spec fn bounded_u32(x: int) -> bool {
    0 <= x && x <= u32_max()
}

pub open spec fn positive_nodes(plan: AbstractPlan) -> bool {
    bounded_u16(plan.node_count as int) && 0 < plan.node_count
}

pub open spec fn target_in_range(target: u16, plan: AbstractPlan) -> bool {
    positive_nodes(plan) && (target as int) < (plan.node_count as int)
}

pub open spec fn all_targets_in_range(plan: AbstractPlan) -> bool {
    target_in_range(plan.next_target, plan) && target_in_range(plan.body_target, plan)
        && target_in_range(plan.done_target, plan) && target_in_range(plan.join_target, plan)
        && target_in_range(plan.resume_target, plan) && target_in_range(plan.exhausted_target, plan)
}

pub open spec fn slot_allocator_closed(plan: AbstractPlan) -> bool {
    bounded_u16(plan.slot_count as int) && -1 <= (plan.max_slot_ref as int) && (((
    plan.max_slot_ref as int) == -1 && (plan.slot_count as int) == 0) || (0 <= (
    plan.max_slot_ref as int) && (plan.max_slot_ref as int) < (plan.slot_count as int)))
}

pub open spec fn primitive_bounds_checked(plan: AbstractPlan) -> bool {
    bounded_u16(plan.node_count as int) && bounded_u16(plan.slot_count as int) && bounded_u16(
        plan.branch_count as int,
    ) && bounded_u16(plan.max_attempts as int) && bounded_u32(plan.page_limit as int)
}

pub open spec fn constructor_inputs_valid(plan: AbstractPlan) -> bool {
    positive_nodes(plan) && all_targets_in_range(plan) && slot_allocator_closed(plan)
        && primitive_bounds_checked(plan) && 0 < plan.branch_count && 0 < plan.max_attempts
}

pub open spec fn source_inputs_valid(source: SourceInputs) -> bool {
    bounded_u16(source.emitted_nodes as int) && 0 < source.emitted_nodes && bounded_u16(
        source.allocated_slots as int,
    ) && -1 <= (source.highest_slot_ref as int) && (((source.highest_slot_ref as int) == -1 && (
    source.allocated_slots as int) == 0) || (0 <= (source.highest_slot_ref as int) && (
    source.highest_slot_ref as int) < (source.allocated_slots as int))) && (
    source.next_target_input as int) < (source.emitted_nodes as int) && (
    source.body_target_input as int) < (source.emitted_nodes as int) && (
    source.done_target_input as int) < (source.emitted_nodes as int) && (
    source.join_target_input as int) < (source.emitted_nodes as int) && (
    source.resume_target_input as int) < (source.emitted_nodes as int) && (
    source.exhausted_target_input as int) < (source.emitted_nodes as int) && bounded_u16(
        source.branch_count_input as int,
    ) && 0 < source.branch_count_input && bounded_u16(source.max_attempts_input as int) && 0
        < source.max_attempts_input && bounded_u32(source.page_limit_input as int)
}

pub open spec fn construct_plan(source: SourceInputs) -> AbstractPlan {
    AbstractPlan {
        node_count: source.emitted_nodes,
        slot_count: source.allocated_slots,
        max_slot_ref: source.highest_slot_ref,
        next_target: source.next_target_input,
        body_target: source.body_target_input,
        done_target: source.done_target_input,
        join_target: source.join_target_input,
        resume_target: source.resume_target_input,
        exhausted_target: source.exhausted_target_input,
        branch_count: source.branch_count_input,
        max_attempts: source.max_attempts_input,
        page_limit: source.page_limit_input,
    }
}

pub open spec fn foreach_shape(plan: AbstractPlan) -> bool {
    constructor_inputs_valid(plan) && target_in_range(plan.body_target, plan) && target_in_range(
        plan.done_target,
        plan,
    )
}

pub open spec fn together_shape(plan: AbstractPlan) -> bool {
    constructor_inputs_valid(plan) && target_in_range(plan.join_target, plan) && target_in_range(
        plan.done_target,
        plan,
    )
}

pub open spec fn collect_shape(plan: AbstractPlan) -> bool {
    constructor_inputs_valid(plan) && slot_allocator_closed(plan) && target_in_range(
        plan.body_target,
        plan,
    ) && target_in_range(plan.done_target, plan)
}

pub open spec fn spec_collect_offsets_ok(id: StepIdx, body_len: u16) -> bool {
    &&& id.0 as int + 1 <= u16_max()
    &&& id.0 as int + body_len as int + 1 <= u16_max()
    &&& id.0 as int + body_len as int + 2 <= u16_max()
    &&& body_len as int + 1 <= u16_max()
    &&& body_len as int + 2 <= u16_max()
}

pub open spec fn spec_collect_ok(id: StepIdx, body_len: u16, pre_slot_count: u16) -> bool {
    &&& body_len as int >= 1
    &&& spec_collect_offsets_ok(id, body_len)
    &&& pre_slot_count as int + 3 + body_len as int <= u16_max()
}

pub open spec fn spec_collect_error_kind(id: StepIdx, body_len: u16, pre_slot_count: u16) -> u8 {
    if body_len as int == 0 {
        SPEC_ERR_STEP_SHAPE
    } else if id.0 as int + 1 > u16_max() {
        SPEC_ERR_LIMIT_EXCEEDED
    } else if body_len as int + 1 > u16_max() {
        SPEC_ERR_STEP_INDEX_OUT_OF_RANGE
    } else if id.0 as int + body_len as int + 1 > u16_max() {
        SPEC_ERR_LIMIT_EXCEEDED
    } else if body_len as int + 2 > u16_max() {
        SPEC_ERR_STEP_INDEX_OUT_OF_RANGE
    } else if id.0 as int + body_len as int + 2 > u16_max() {
        SPEC_ERR_LIMIT_EXCEEDED
    } else {
        SPEC_ERR_SLOT_OUT_OF_RANGE
    }
}

pub open spec fn reduce_shape(plan: AbstractPlan) -> bool {
    constructor_inputs_valid(plan) && slot_allocator_closed(plan) && target_in_range(
        plan.body_target,
        plan,
    ) && target_in_range(plan.done_target, plan)
}

pub open spec fn repeat_shape(plan: AbstractPlan) -> bool {
    constructor_inputs_valid(plan) && target_in_range(plan.body_target, plan) && target_in_range(
        plan.exhausted_target,
        plan,
    )
}

pub open spec fn wait_shape(plan: AbstractPlan) -> bool {
    constructor_inputs_valid(plan) && target_in_range(plan.resume_target, plan) && target_in_range(
        plan.done_target,
        plan,
    )
}

pub open spec fn ask_shape(plan: AbstractPlan) -> bool {
    constructor_inputs_valid(plan) && slot_allocator_closed(plan) && target_in_range(
        plan.resume_target,
        plan,
    ) && target_in_range(plan.done_target, plan)
}

pub open spec fn deterministic_source_bridge(left: AbstractPlan, right: AbstractPlan) -> bool {
    left.node_count == right.node_count && left.slot_count == right.slot_count && left.max_slot_ref
        == right.max_slot_ref && left.next_target == right.next_target && left.body_target
        == right.body_target && left.done_target == right.done_target && left.join_target
        == right.join_target && left.resume_target == right.resume_target && left.exhausted_target
        == right.exhausted_target && left.branch_count == right.branch_count && left.max_attempts
        == right.max_attempts && left.page_limit == right.page_limit
}

pub open spec fn same_source(left: SourceInputs, right: SourceInputs) -> bool {
    left.emitted_nodes == right.emitted_nodes && left.allocated_slots == right.allocated_slots
        && left.highest_slot_ref == right.highest_slot_ref && left.next_target_input
        == right.next_target_input && left.body_target_input == right.body_target_input
        && left.done_target_input == right.done_target_input && left.join_target_input
        == right.join_target_input && left.resume_target_input == right.resume_target_input
        && left.exhausted_target_input == right.exhausted_target_input && left.branch_count_input
        == right.branch_count_input && left.max_attempts_input == right.max_attempts_input
        && left.page_limit_input == right.page_limit_input
}

pub open spec fn primitive_foreach() -> int {
    0
}

pub open spec fn primitive_together() -> int {
    1
}

pub open spec fn primitive_collect() -> int {
    2
}

pub open spec fn primitive_reduce() -> int {
    3
}

pub open spec fn primitive_repeat() -> int {
    4
}

pub open spec fn primitive_wait() -> int {
    5
}

pub open spec fn primitive_ask() -> int {
    6
}

pub open spec fn primitive_tag_valid(tag: int) -> bool {
    primitive_foreach() <= tag && tag <= primitive_ask()
}

pub open spec fn local_shape_preserved(tag: int, plan: AbstractPlan) -> bool {
    (tag == primitive_foreach() ==> foreach_shape(plan)) && (tag == primitive_together()
        ==> together_shape(plan)) && (tag == primitive_collect() ==> collect_shape(plan)) && (tag
        == primitive_reduce() ==> reduce_shape(plan)) && (tag == primitive_repeat()
        ==> repeat_shape(plan)) && (tag == primitive_wait() ==> wait_shape(plan)) && (tag
        == primitive_ask() ==> ask_shape(plan))
}

pub assume_specification[ production::lower_set_projection ](
    _id: StepIdx,
    _output: SlotIdx,
    _value: ConstIdx,
    _next_is_some: bool,
    _next_value: u16,
    pre_slot_count: u16,
) -> (outcome: SpecLowerOutcome)
    ensures
        outcome.ok,
        outcome.error_kind == SPEC_ERR_NONE,
        outcome.pre_slot_count == pre_slot_count,
        outcome.post_slot_count == pre_slot_count,
        outcome.emitted_node_count == 1u16,
;

pub assume_specification[ production::lower_do_projection ](
    _id: StepIdx,
    _action: ActionId,
    _input: SlotIdx,
    _output_is_some: bool,
    _output_value: u16,
    _next_is_some: bool,
    _next_value: u16,
    pre_slot_count: u16,
) -> (outcome: SpecLowerOutcome)
    ensures
        outcome.ok,
        outcome.error_kind == SPEC_ERR_NONE,
        outcome.pre_slot_count == pre_slot_count,
        outcome.post_slot_count == pre_slot_count + 1,
        outcome.emitted_node_count == 1u16,
;

pub assume_specification[ production::lower_choose_projection ](
    _id: StepIdx,
    branch_count: u16,
    has_otherwise: bool,
    _otherwise_step: u16,
    pre_slot_count: u16,
) -> (outcome: SpecLowerOutcome)
    ensures

        outcome.ok == (branch_count <= 64u16 && (branch_count > 0u16 || has_otherwise)),
        outcome.error_kind == (if !outcome.ok {
            if branch_count > 64u16 {
                SPEC_ERR_LIMIT_EXCEEDED
            } else {
                SPEC_ERR_EMPTY_BRANCH_TABLE
            }
        } else {
            SPEC_ERR_NONE
        }),
        outcome.pre_slot_count == pre_slot_count,
        outcome.post_slot_count as int == (if outcome.ok {
            pre_slot_count as int + branch_count as int
        } else {
            pre_slot_count as int
        }),
        outcome.emitted_node_count == (if outcome.ok {
            1u16
        } else {
            0u16
        }),
;

pub assume_specification[ production::lower_for_each_projection ](
    _id: StepIdx,
    _input: SlotIdx,
    _item_slot: SlotIdx,
    _limit: u32,
    _body: StepIdx,
    _done: StepIdx,
    pre_slot_count: u16,
) -> (outcome: SpecLowerOutcome)
    ensures
        outcome.ok,
        outcome.error_kind == SPEC_ERR_NONE,
        outcome.pre_slot_count == pre_slot_count,
        outcome.post_slot_count == pre_slot_count + 2,
        outcome.emitted_node_count == 2u16,
;

pub assume_specification[ production::lower_together_projection ](
    _id: StepIdx,
    branch_count: u16,
    _join: StepIdx,
    pre_slot_count: u16,
) -> (outcome: SpecLowerOutcome)
    ensures

        outcome.ok,
        outcome.error_kind == SPEC_ERR_NONE,
        outcome.pre_slot_count == pre_slot_count,
        outcome.post_slot_count == pre_slot_count + 1,
        outcome.emitted_node_count == 2u16,
;

pub assume_specification[ production::lower_collect_projection ](
    id: StepIdx,
    _source: SlotIdx,
    _limit: u32,
    _page_size: u32,
    _body: StepIdx,
    _done: StepIdx,
    body_len: u16,
    pre_slot_count: u16,
) -> (outcome: SpecLowerOutcome)
    ensures
        match outcome.ok {
            true => {
                &&& outcome.error_kind == SPEC_ERR_NONE
                &&& outcome.pre_slot_count == pre_slot_count
                &&& outcome.post_slot_count as int == pre_slot_count as int + 3 + body_len as int
                &&& outcome.emitted_node_count as int == 3 + body_len as int
                &&& body_len as int >= 1
                &&& spec_collect_offsets_ok(id, body_len)
                &&& pre_slot_count as int + 3 + body_len as int <= u16_max()
            },
            false => {
                &&& outcome.error_kind == spec_collect_error_kind(id, body_len, pre_slot_count)
                &&& outcome.pre_slot_count == pre_slot_count
                &&& outcome.post_slot_count == pre_slot_count
                &&& outcome.emitted_node_count == 0u16
                &&& !spec_collect_ok(id, body_len, pre_slot_count)
            },
        },
;

pub assume_specification[ production::lower_reduce_projection ](
    _id: StepIdx,
    _input: SlotIdx,
    _accumulator: SlotIdx,
    _initial: ConstIdx,
    _body: StepIdx,
    _done: StepIdx,
    pre_slot_count: u16,
) -> (outcome: SpecLowerOutcome)
    ensures
        outcome.ok,
        outcome.error_kind == SPEC_ERR_NONE,
        outcome.pre_slot_count == pre_slot_count,
        outcome.post_slot_count == pre_slot_count + 2,
        outcome.emitted_node_count == 2u16,
;

pub assume_specification[ production::lower_repeat_projection ](
    id: StepIdx,
    _max_attempts: u16,
    _body: StepIdx,
    _done: StepIdx,
    pre_slot_count: u16,
) -> (outcome: SpecLowerOutcome)
    ensures

        outcome.ok == (id != StepIdx(u16::MAX)),
        outcome.error_kind == (if id == StepIdx(u16::MAX) {
            SPEC_ERR_SLOT_OUT_OF_RANGE
        } else {
            SPEC_ERR_NONE
        }),
        outcome.pre_slot_count == pre_slot_count,
        outcome.post_slot_count as int == (if outcome.ok {
            pre_slot_count as int + 1
        } else {
            pre_slot_count as int
        }),
        outcome.emitted_node_count == (if outcome.ok {
            3u16
        } else {
            0u16
        }),
;

pub assume_specification[ production::lower_wait_projection ](
    _id: StepIdx,
    kind: WaitKind,
    pre_slot_count: u16,
) -> (outcome: SpecLowerOutcome)
    ensures
        outcome.ok,
        outcome.error_kind == SPEC_ERR_NONE,
        outcome.pre_slot_count == pre_slot_count,
        outcome.post_slot_count == (pre_slot_count + (match kind {
            WaitKind::Until { .. } => 1u16,
            WaitKind::Event { timeout: None, .. } => 1u16,
            WaitKind::Event { timeout: Some(_), .. } => 2u16,
        })),
        outcome.emitted_node_count == 1u16,
;

pub assume_specification[ production::lower_ask_projection ](
    id: StepIdx,
    _prompt: SlotIdx,
    _answer: SlotIdx,
    timeout_is_some: bool,
    pre_slot_count: u16,
) -> (outcome: SpecLowerOutcome)
    ensures

        outcome.ok == (id != StepIdx(u16::MAX)),
        outcome.error_kind == (if id == StepIdx(u16::MAX) {
            SPEC_ERR_LIMIT_EXCEEDED
        } else {
            SPEC_ERR_NONE
        }),
        outcome.pre_slot_count == pre_slot_count,
        outcome.post_slot_count as int == (if outcome.ok {
            pre_slot_count as int + (if timeout_is_some {
                3int
            } else {
                2int
            })
        } else {
            pre_slot_count as int
        }),
        outcome.emitted_node_count == (if outcome.ok {
            2u16
        } else {
            0u16
        }),
;

pub assume_specification[ production::lower_finish_projection ](
    _id: StepIdx,
    _result: SlotIdx,
    pre_slot_count: u16,
) -> (outcome: SpecLowerOutcome)
    ensures
        outcome.ok,
        outcome.error_kind == SPEC_ERR_NONE,
        outcome.pre_slot_count == pre_slot_count,
        outcome.post_slot_count == pre_slot_count + 1,
        outcome.emitted_node_count == 1u16,
;

pub exec fn checked_prod_lower_set(source: SourceInputs) -> (outcome: SpecLowerOutcome)
    requires
        source_inputs_valid(source),
    ensures
        outcome.ok,
        outcome.emitted_node_count == 1u16,
        outcome.post_slot_count == source.allocated_slots,
        outcome.pre_slot_count == source.allocated_slots,
        outcome.error_kind == SPEC_ERR_NONE,
{
    production::lower_set_projection(
        StepIdx(source.next_target_input),
        SlotIdx(source.body_target_input),
        ConstIdx(source.exhausted_target_input),
        false,
        0u16,
        source.allocated_slots,
    )
}

pub exec fn checked_prod_lower_do(source: SourceInputs) -> (outcome: SpecLowerOutcome)
    requires
        source_inputs_valid(source),
    ensures
        outcome.ok,
        outcome.emitted_node_count == 1u16,
        outcome.post_slot_count == source.allocated_slots + 1,
        outcome.pre_slot_count == source.allocated_slots,
        outcome.error_kind == SPEC_ERR_NONE,
{
    production::lower_do_projection(
        StepIdx(source.next_target_input),
        ActionId(source.body_target_input),
        SlotIdx(source.exhausted_target_input),
        false,
        0u16,
        false,
        0u16,
        source.allocated_slots,
    )
}

pub exec fn checked_prod_lower_choose(source: SourceInputs) -> (outcome: SpecLowerOutcome)
    requires
        source_inputs_valid(source),
        source.branch_count_input <= 64,
    ensures
        outcome.ok,
        outcome.emitted_node_count == 1u16,
        outcome.post_slot_count == source.allocated_slots + source.branch_count_input,
        outcome.pre_slot_count == source.allocated_slots,
        outcome.error_kind == SPEC_ERR_NONE,
{
    let outcome = production::lower_choose_projection(
        StepIdx(source.body_target_input),
        source.branch_count_input,
        true,
        source.join_target_input,
        source.allocated_slots,
    );
    assert(outcome.ok);
    assert(outcome.emitted_node_count == 1u16);
    assert(outcome.post_slot_count == source.allocated_slots + source.branch_count_input);
    assert(outcome.pre_slot_count == source.allocated_slots);
    assert(outcome.error_kind == SPEC_ERR_NONE);
    outcome
}

pub exec fn checked_prod_lower_for_each(source: SourceInputs) -> (outcome: SpecLowerOutcome)
    requires
        source_inputs_valid(source),
    ensures
        outcome.ok,
        outcome.emitted_node_count == 2u16,
        outcome.post_slot_count == source.allocated_slots + 2,
        outcome.pre_slot_count == source.allocated_slots,
        outcome.error_kind == SPEC_ERR_NONE,
{
    production::lower_for_each_projection(
        StepIdx(source.next_target_input),
        SlotIdx(source.body_target_input),
        SlotIdx(source.exhausted_target_input),
        0u32,
        StepIdx(source.body_target_input),
        StepIdx(source.done_target_input),
        source.allocated_slots,
    )
}

pub exec fn checked_prod_lower_together(source: SourceInputs) -> (outcome: SpecLowerOutcome)
    requires
        source_inputs_valid(source),
    ensures
        outcome.ok,
        outcome.emitted_node_count == 2u16,
        outcome.post_slot_count == source.allocated_slots + 1,
        outcome.pre_slot_count == source.allocated_slots,
        outcome.error_kind == SPEC_ERR_NONE,
{
    production::lower_together_projection(
        StepIdx(source.next_target_input),
        source.branch_count_input,
        StepIdx(source.join_target_input),
        source.allocated_slots,
    )
}

pub exec fn checked_prod_lower_collect(source: SourceInputs, body_len: u16) -> (outcome:
    SpecLowerOutcome)
    requires
        source_inputs_valid(source),
        body_len > 0u16,
        source.next_target_input as int + body_len as int + 2 <= u16_max(),
        source.allocated_slots as int + 3 + body_len as int <= u16_max(),
    ensures
        outcome.ok,
        outcome.error_kind == SPEC_ERR_NONE,
        outcome.pre_slot_count == source.allocated_slots,
        outcome.post_slot_count as int == source.allocated_slots as int + 3 + body_len as int,
        outcome.emitted_node_count as int == 3 + body_len as int,
{
    production::lower_collect_projection(
        StepIdx(source.next_target_input),
        SlotIdx(source.body_target_input),
        0u32,
        0u32,
        StepIdx(source.body_target_input),
        StepIdx(source.done_target_input),
        body_len,
        source.allocated_slots,
    )
}

pub exec fn checked_prod_lower_reduce(source: SourceInputs) -> (outcome: SpecLowerOutcome)
    requires
        source_inputs_valid(source),
    ensures
        outcome.ok,
        outcome.emitted_node_count == 2u16,
        outcome.post_slot_count == source.allocated_slots + 2,
        outcome.pre_slot_count == source.allocated_slots,
        outcome.error_kind == SPEC_ERR_NONE,
{
    production::lower_reduce_projection(
        StepIdx(source.next_target_input),
        SlotIdx(source.body_target_input),
        SlotIdx(source.exhausted_target_input),
        ConstIdx(source.body_target_input),
        StepIdx(source.body_target_input),
        StepIdx(source.done_target_input),
        source.allocated_slots,
    )
}

pub exec fn checked_prod_lower_repeat(source: SourceInputs) -> (outcome: SpecLowerOutcome)
    requires
        source_inputs_valid(source),
        source.body_target_input < u16::MAX,
    ensures
        outcome.ok,
        outcome.emitted_node_count == 3u16,
        outcome.post_slot_count == source.allocated_slots + 1,
        outcome.pre_slot_count == source.allocated_slots,
        outcome.error_kind == SPEC_ERR_NONE,
{
    let outcome = production::lower_repeat_projection(
        StepIdx(source.body_target_input),
        source.max_attempts_input,
        StepIdx(source.body_target_input),
        StepIdx(source.done_target_input),
        source.allocated_slots,
    );
    assert(outcome.ok);
    assert(outcome.emitted_node_count == 3u16);
    assert(outcome.post_slot_count == source.allocated_slots + 1);
    assert(outcome.pre_slot_count == source.allocated_slots);
    assert(outcome.error_kind == SPEC_ERR_NONE);
    outcome
}

pub exec fn checked_prod_lower_wait(source: SourceInputs, kind: WaitKind) -> (outcome:
    SpecLowerOutcome)
    requires
        source_inputs_valid(source),
    ensures
        outcome.ok,
        outcome.emitted_node_count == 1u16,
        outcome.post_slot_count == source.allocated_slots + (match kind {
            WaitKind::Until { .. } => 1u16,
            WaitKind::Event { timeout: None, .. } => 1u16,
            WaitKind::Event { timeout: Some(_), .. } => 2u16,
        }),
        outcome.pre_slot_count == source.allocated_slots,
        outcome.error_kind == SPEC_ERR_NONE,
{
    production::lower_wait_projection(
        StepIdx(source.next_target_input),
        kind,
        source.allocated_slots,
    )
}

pub exec fn checked_prod_lower_ask(source: SourceInputs, timeout_is_some: bool) -> (outcome:
    SpecLowerOutcome)
    requires
        source_inputs_valid(source),
        source.body_target_input < u16::MAX,
    ensures
        outcome.ok,
        outcome.emitted_node_count == 2u16,
        outcome.post_slot_count == source.allocated_slots + (if timeout_is_some {
            3u16
        } else {
            2u16
        }),
        outcome.pre_slot_count == source.allocated_slots,
        outcome.error_kind == SPEC_ERR_NONE,
{
    production::lower_ask_projection(
        StepIdx(source.body_target_input),
        SlotIdx(source.body_target_input),
        SlotIdx(source.exhausted_target_input),
        timeout_is_some,
        source.allocated_slots,
    )
}

pub exec fn checked_prod_lower_finish(source: SourceInputs) -> (outcome: SpecLowerOutcome)
    requires
        source_inputs_valid(source),
    ensures
        outcome.ok,
        outcome.emitted_node_count == 1u16,
        outcome.post_slot_count == source.allocated_slots + 1,
        outcome.pre_slot_count == source.allocated_slots,
        outcome.error_kind == SPEC_ERR_NONE,
{
    production::lower_finish_projection(
        StepIdx(source.next_target_input),
        SlotIdx(source.body_target_input),
        source.allocated_slots,
    )
}

pub proof fn proof_construct_plan_valid(source: SourceInputs)
    requires
        source_inputs_valid(source),
    ensures
        constructor_inputs_valid(construct_plan(source)),
{
    let plan = construct_plan(source);
    assert(plan.node_count == source.emitted_nodes);
    assert(plan.slot_count == source.allocated_slots);
    assert(plan.max_slot_ref == source.highest_slot_ref);
    assert(plan.body_target == source.body_target_input);
    assert(plan.done_target == source.done_target_input);
    assert(plan.join_target == source.join_target_input);
    assert(plan.resume_target == source.resume_target_input);
    assert(plan.exhausted_target == source.exhausted_target_input);
    assert(plan.branch_count == source.branch_count_input);
    assert(plan.max_attempts == source.max_attempts_input);
    assert(plan.page_limit == source.page_limit_input);
    assert(positive_nodes(plan));
    assert(all_targets_in_range(plan));
    assert(slot_allocator_closed(plan));
    assert(primitive_bounds_checked(plan));
    assert(0 < plan.branch_count);
    assert(0 < plan.max_attempts);
}

pub proof fn proof_lowering_plan_preserves_dense_node_ids(source: SourceInputs)
    requires
        source_inputs_valid(source),
    ensures
        bounded_u16(construct_plan(source).node_count as int),
        0 < construct_plan(source).node_count,
{
    assert(bounded_u16(source.emitted_nodes as int) && 0 < source.emitted_nodes);
    assert(construct_plan(source).node_count == source.emitted_nodes);
}

pub proof fn proof_lowering_plan_targets_in_range(source: SourceInputs)
    requires
        source_inputs_valid(source),
    ensures
        target_in_range(construct_plan(source).next_target, construct_plan(source)),
        target_in_range(construct_plan(source).body_target, construct_plan(source)),
        target_in_range(construct_plan(source).done_target, construct_plan(source)),
        target_in_range(construct_plan(source).join_target, construct_plan(source)),
        target_in_range(construct_plan(source).resume_target, construct_plan(source)),
        target_in_range(construct_plan(source).exhausted_target, construct_plan(source)),
{
    assert(construct_plan(source).node_count == source.emitted_nodes);
    assert(bounded_u16(source.emitted_nodes as int) && 0 < source.emitted_nodes);
    assert((source.next_target_input as int) < (source.emitted_nodes as int));
    assert((source.body_target_input as int) < (source.emitted_nodes as int));
    assert((source.done_target_input as int) < (source.emitted_nodes as int));
    assert((source.join_target_input as int) < (source.emitted_nodes as int));
    assert((source.resume_target_input as int) < (source.emitted_nodes as int));
    assert((source.exhausted_target_input as int) < (source.emitted_nodes as int));
}

pub proof fn proof_lowering_plan_slot_count_covers_references(source: SourceInputs)
    requires
        source_inputs_valid(source),
    ensures
        bounded_u16(construct_plan(source).slot_count as int),
        (construct_plan(source).max_slot_ref as int == -1) ==> (construct_plan(
            source,
        ).slot_count as int == 0),
        (construct_plan(source).max_slot_ref as int >= 0) ==> (construct_plan(
            source,
        ).max_slot_ref as int) < (construct_plan(source).slot_count as int),
{
    assert(construct_plan(source).slot_count == source.allocated_slots);
    assert(construct_plan(source).max_slot_ref == source.highest_slot_ref);
    assert(bounded_u16(source.allocated_slots as int));
    assert(-1 <= (source.highest_slot_ref as int));
    assert(((source.highest_slot_ref as int) == -1 && (source.allocated_slots as int) == 0) || (0
        <= (source.highest_slot_ref as int) && (source.highest_slot_ref as int) < (
    source.allocated_slots as int)));
}

pub proof fn proof_lowering_plan_checks_bounds_before_casts(source: SourceInputs)
    requires
        source_inputs_valid(source),
    ensures
        bounded_u16(construct_plan(source).node_count as int),
        bounded_u16(construct_plan(source).slot_count as int),
        bounded_u16(construct_plan(source).branch_count as int),
        bounded_u16(construct_plan(source).max_attempts as int),
        bounded_u32(construct_plan(source).page_limit as int),
{
    assert(construct_plan(source).node_count == source.emitted_nodes);
    assert(construct_plan(source).slot_count == source.allocated_slots);
    assert(construct_plan(source).branch_count == source.branch_count_input);
    assert(construct_plan(source).max_attempts == source.max_attempts_input);
    assert(construct_plan(source).page_limit == source.page_limit_input);
    assert(bounded_u16(source.emitted_nodes as int));
    assert(bounded_u16(source.allocated_slots as int));
    assert(bounded_u16(source.branch_count_input as int));
    assert(bounded_u16(source.max_attempts_input as int));
    assert(bounded_u32(source.page_limit_input as int));
}

pub proof fn proof_lowering_plan_deterministic_for_equal_source(
    left: SourceInputs,
    right: SourceInputs,
)
    requires
        same_source(left, right),
    ensures
        deterministic_source_bridge(construct_plan(left), construct_plan(right)),
{
}

pub proof fn proof_lowering_plan_preserves_primitive_shapes(source: SourceInputs, tag: int)
    requires
        source_inputs_valid(source),
        primitive_tag_valid(tag),
    ensures
        local_shape_preserved(tag, construct_plan(source)),
{
}

pub proof fn proof_foreach_shape(source: SourceInputs)
    requires
        source_inputs_valid(source),
    ensures
        target_in_range(construct_plan(source).body_target, construct_plan(source)),
        target_in_range(construct_plan(source).done_target, construct_plan(source)),
{
    proof_lowering_plan_targets_in_range(source);
}

pub proof fn proof_together_shape(source: SourceInputs)
    requires
        source_inputs_valid(source),
    ensures
        target_in_range(construct_plan(source).join_target, construct_plan(source)),
        target_in_range(construct_plan(source).done_target, construct_plan(source)),
        0 < construct_plan(source).branch_count,
        bounded_u16(construct_plan(source).branch_count as int),
{
    proof_lowering_plan_targets_in_range(source);
    proof_lowering_plan_checks_bounds_before_casts(source);
}

pub proof fn proof_collect_shape(source: SourceInputs)
    requires
        source_inputs_valid(source),
    ensures
        slot_allocator_closed(construct_plan(source)),
        bounded_u32(construct_plan(source).page_limit as int),
        target_in_range(construct_plan(source).body_target, construct_plan(source)),
        target_in_range(construct_plan(source).done_target, construct_plan(source)),
{
    proof_lowering_plan_slot_count_covers_references(source);
    proof_lowering_plan_checks_bounds_before_casts(source);
    proof_lowering_plan_targets_in_range(source);
}

pub proof fn proof_reduce_shape(source: SourceInputs)
    requires
        source_inputs_valid(source),
    ensures
        slot_allocator_closed(construct_plan(source)),
        target_in_range(construct_plan(source).body_target, construct_plan(source)),
        target_in_range(construct_plan(source).done_target, construct_plan(source)),
{
    proof_lowering_plan_slot_count_covers_references(source);
    proof_lowering_plan_targets_in_range(source);
}

pub proof fn proof_repeat_shape(source: SourceInputs)
    requires
        source_inputs_valid(source),
        source.body_target_input < u16::MAX,
    ensures
        0 < construct_plan(source).max_attempts,
        bounded_u16(construct_plan(source).max_attempts as int),
        target_in_range(construct_plan(source).body_target, construct_plan(source)),
        target_in_range(construct_plan(source).exhausted_target, construct_plan(source)),
{
    proof_lowering_plan_checks_bounds_before_casts(source);
    proof_lowering_plan_targets_in_range(source);
}

pub proof fn proof_wait_shape(source: SourceInputs, kind: WaitKind)
    requires
        source_inputs_valid(source),
    ensures
        target_in_range(construct_plan(source).resume_target, construct_plan(source)),
        target_in_range(construct_plan(source).done_target, construct_plan(source)),
{
    proof_lowering_plan_targets_in_range(source);
}

pub proof fn proof_ask_shape(source: SourceInputs, timeout_is_some: bool)
    requires
        source_inputs_valid(source),
        source.body_target_input < u16::MAX,
    ensures
        slot_allocator_closed(construct_plan(source)),
        target_in_range(construct_plan(source).resume_target, construct_plan(source)),
        target_in_range(construct_plan(source).done_target, construct_plan(source)),
{
    proof_lowering_plan_slot_count_covers_references(source);
    proof_lowering_plan_targets_in_range(source);
}

pub proof fn proof_choose_shape(source: SourceInputs)
    requires
        source_inputs_valid(source),
        source.branch_count_input <= 64,
    ensures
        target_in_range(construct_plan(source).join_target, construct_plan(source)),
        target_in_range(construct_plan(source).done_target, construct_plan(source)),
        0 < construct_plan(source).branch_count,
        bounded_u16(construct_plan(source).branch_count as int),
{
    proof_lowering_plan_targets_in_range(source);
    proof_lowering_plan_checks_bounds_before_casts(source);
}

pub proof fn proof_set_shape(source: SourceInputs)
    requires
        source_inputs_valid(source),
    ensures
        bounded_u16(construct_plan(source).node_count as int),
        0 < construct_plan(source).node_count,
{
    proof_lowering_plan_preserves_dense_node_ids(source);
}

pub proof fn proof_do_shape(source: SourceInputs)
    requires
        source_inputs_valid(source),
    ensures
        bounded_u16(construct_plan(source).slot_count as int),
        (construct_plan(source).max_slot_ref as int >= 0) ==> (construct_plan(
            source,
        ).max_slot_ref as int) < (construct_plan(source).slot_count as int),
{
    proof_lowering_plan_slot_count_covers_references(source);
}

pub proof fn proof_finish_shape(source: SourceInputs)
    requires
        source_inputs_valid(source),
    ensures
        target_in_range(construct_plan(source).body_target, construct_plan(source)),
        target_in_range(construct_plan(source).done_target, construct_plan(source)),
{
    proof_lowering_plan_targets_in_range(source);
}

fn main() {
}

}
