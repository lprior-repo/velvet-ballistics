// `crates/vb_compile/src/mod_compile_lowering/bounded_collect.rs:225-242`.
// `allocate_collect_slots` returns (bounded_collect.rs:126-134);
//   - `StepIdx` (u16 newtype)              <- crates/vb_core/src/ids/mod.rs:49-49
//   - `StepIdx::new`                       <- crates/vb_core/src/ids/mod.rs:17-19
//   - `StepIdx::get`                       <- crates/vb_core/src/ids/mod.rs:49-49
//   - `StepIdx::checked_add`               <- crates/vb_core/src/ids/parts/chunk_001_custom_types.rs:159-164
//   - `lower_bounded_collect`              <- crates/vb_compile/src/mod_compile_lowering/bounded_collect.rs:225-242
//   - `plan_compute_edges`                 <- crates/vb_compile/src/mod_compile_lowering/bounded_collect.rs:96-106
//   - `CollectStart` / `CollectNext` /
//     `CollectFinish`                      <- crates/vb_core/src/workflow/node_kind.rs:70-89
//   - `SlotCompiler::record_slot`          <- crates/vb_compile/src/mod_compile_lowering/part_08.rs:95-101
//   - `SlotCompiler::allocate_slot`        <- crates/vb_compile/src/mod_compile_lowering/part_08.rs:28-35
//   - `emit_scoped_flat_body`              <- crates/vb_compile/src/mod_compile_lowering/canonical_branch_body.rs:18-39
use vstd::prelude::*;

verus! {

#[path = "extern_collect_ir_structure.rs"]
mod production;

pub use production::{
    lower_bounded_collect_ir_projection,
    SpecCollectIROutcome,
    StepIdx,
    SlotIdx,
    KIND_COLLECT_FINISH,
    KIND_COLLECT_NEXT,
    KIND_COLLECT_START,
    SPEC_ERR_INDEX_RANGE,
    SPEC_ERR_LIMIT_EXCEEDED,
    SPEC_ERR_NONE,
    SPEC_ERR_SLOT_RANGE,
    SPEC_ERR_STEP_SHAPE,
};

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

pub open spec fn spec_collect_ir_ok(
    id: int,
    source: int,
    limit: int,
    page_size: int,
    body_len: int,
    body_node_count: int,
    pre_slot_count: int,
) -> bool {
    body_len >= 1 && id + 1 <= u16_max() && body_len + 1 <= u16_max() && id + body_len + 1
        <= u16_max() && body_len + 2 <= u16_max() && id + body_len + 2 <= u16_max()
        && pre_slot_count + 3 + body_len <= u16_max()
}

pub open spec fn spec_collect_ir_error_kind(
    id: int,
    source: int,
    limit: int,
    page_size: int,
    body_len: int,
    body_node_count: int,
    pre_slot_count: int,
) -> u8 {
    if body_len == 0 {
        SPEC_ERR_STEP_SHAPE
    } else if id + 1 > u16_max() {
        SPEC_ERR_LIMIT_EXCEEDED
    } else if body_len + 1 > u16_max() {
        SPEC_ERR_INDEX_RANGE
    } else if id + body_len + 1 > u16_max() {
        SPEC_ERR_LIMIT_EXCEEDED
    } else if body_len + 2 > u16_max() {
        SPEC_ERR_INDEX_RANGE
    } else if id + body_len + 2 > u16_max() {
        SPEC_ERR_LIMIT_EXCEEDED
    } else {
        SPEC_ERR_SLOT_RANGE
    }
}

pub open spec fn collect_ir_inputs_valid(
    id: int,
    source: int,
    limit: int,
    page_size: int,
    body_len: int,
    body_node_count: int,
    pre_slot_count: int,
) -> bool {
    bounded_u16(id) && id + body_len + 2 <= u16_max() && body_len >= 1 && body_len + 1 <= u16_max()
        && body_len + 2 <= u16_max() && body_len <= body_node_count && bounded_u16(body_node_count)
        && bounded_u16(source) && 1 <= limit && limit <= u32_max() && 1 <= page_size && page_size
        <= u32_max() && bounded_u16(pre_slot_count) && pre_slot_count + 3 + body_len <= u16_max()
}

pub open spec fn spec_collect_ir_outcome(
    id: int,
    source: int,
    limit: int,
    page_size: int,
    body_len: int,
    body_node_count: int,
    pre_slot_count: int,
) -> SpecCollectIROutcome {
    SpecCollectIROutcome {
        ok: spec_collect_ir_ok(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ),
        error_kind: spec_collect_ir_error_kind(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ),
        pre_slot_count: pre_slot_count as u16,
        post_slot_count: (if spec_collect_ir_ok(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ) {
            pre_slot_count + 3 + body_len
        } else {
            pre_slot_count
        }) as u16,
        emitted_node_count: (if spec_collect_ir_ok(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ) {
            3 + body_node_count
        } else {
            0
        }) as u32,
        collector_slot: (if spec_collect_ir_ok(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ) {
            pre_slot_count + 1
        } else {
            0
        }) as u16,
        finish_slot: (if spec_collect_ir_ok(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ) {
            pre_slot_count + 2
        } else {
            0
        }) as u16,
        start_step_id: (if spec_collect_ir_ok(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ) {
            id
        } else {
            0
        }) as u16,
        start_source: (if spec_collect_ir_ok(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ) {
            source
        } else {
            0
        }) as u16,
        start_limit: (if spec_collect_ir_ok(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ) {
            limit
        } else {
            0
        }) as u32,
        start_page_size: (if spec_collect_ir_ok(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ) {
            page_size
        } else {
            0
        }) as u32,
        start_body_id: (if spec_collect_ir_ok(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ) {
            id + 1
        } else {
            0
        }) as u16,
        start_done_id: (if spec_collect_ir_ok(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ) {
            id + body_len + 2
        } else {
            0
        }) as u16,
        body_first_step_id: (if spec_collect_ir_ok(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ) {
            id + 1
        } else {
            0
        }) as u16,
        body_last_step_id: (if spec_collect_ir_ok(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ) {
            id + body_len
        } else {
            0
        }) as u16,
        body_first_output_slot: (if spec_collect_ir_ok(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ) {
            pre_slot_count + 3
        } else {
            0
        }) as u16,
        body_last_output_slot: (if spec_collect_ir_ok(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ) {
            pre_slot_count + 3 + body_len - 1
        } else {
            0
        }) as u16,
        next_step_id: (if spec_collect_ir_ok(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ) {
            id + body_len + 1
        } else {
            0
        }) as u16,
        next_collector_slot: (if spec_collect_ir_ok(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ) {
            pre_slot_count + 1
        } else {
            0
        }) as u16,
        next_body_id: (if spec_collect_ir_ok(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ) {
            id + 1
        } else {
            0
        }) as u16,
        next_done_id: (if spec_collect_ir_ok(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ) {
            id + body_len + 2
        } else {
            0
        }) as u16,
        finish_step_id: (if spec_collect_ir_ok(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ) {
            id + body_len + 2
        } else {
            0
        }) as u16,
        finish_collector_slot: (if spec_collect_ir_ok(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ) {
            pre_slot_count + 1
        } else {
            0
        }) as u16,
        node_0_kind: (if spec_collect_ir_ok(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ) {
            KIND_COLLECT_START as int
        } else {
            0
        }) as u8,
        next_kind: (if spec_collect_ir_ok(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ) {
            KIND_COLLECT_NEXT as int
        } else {
            0
        }) as u8,
        finish_kind: (if spec_collect_ir_ok(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ) {
            KIND_COLLECT_FINISH as int
        } else {
            0
        }) as u8,
    }
}

pub assume_specification[ production::lower_bounded_collect_ir_projection ](
    id: StepIdx,
    source: SlotIdx,
    limit: u32,
    page_size: u32,
    body_len: u16,
    body_node_count: u16,
    pre_slot_count: u16,
) -> (outcome: SpecCollectIROutcome)
    ensures
        match outcome.ok {
            true => {
                &&& outcome.error_kind == SPEC_ERR_NONE
                &&& spec_collect_ir_ok(
                    id.0 as int,
                    source.0 as int,
                    limit as int,
                    page_size as int,
                    body_len as int,
                    body_node_count as int,
                    pre_slot_count as int,
                )
                &&& outcome.pre_slot_count == pre_slot_count
                &&& outcome.post_slot_count as int == pre_slot_count as int + 3 + body_len as int
                &&& outcome.emitted_node_count as int == body_node_count as int + 3
                &&& outcome.collector_slot as int == pre_slot_count as int + 1
                &&& outcome.finish_slot as int == pre_slot_count as int + 2
                &&& outcome.start_step_id == id.0
                &&& outcome.start_source == source.0
                &&& outcome.start_limit == limit
                &&& outcome.start_page_size == page_size
                &&& outcome.start_body_id as int == id.0 as int + 1
                &&& outcome.start_done_id as int == id.0 as int + body_len as int + 2
                &&& outcome.body_first_step_id as int == id.0 as int + 1
                &&& outcome.body_last_step_id as int == id.0 as int + body_len as int
                &&& outcome.body_first_output_slot as int == pre_slot_count as int + 3
                &&& outcome.body_last_output_slot as int == pre_slot_count as int + 3
                    + body_len as int - 1
                &&& outcome.next_step_id as int == id.0 as int + body_len as int + 1
                &&& outcome.next_collector_slot == outcome.collector_slot
                &&& outcome.next_body_id as int == id.0 as int + 1
                &&& outcome.next_done_id as int == id.0 as int + body_len as int + 2
                &&& outcome.finish_step_id as int == id.0 as int + body_len as int + 2
                &&& outcome.finish_collector_slot == outcome.collector_slot
                &&& outcome.node_0_kind == KIND_COLLECT_START
                &&& outcome.next_kind == KIND_COLLECT_NEXT
                &&& outcome.finish_kind == KIND_COLLECT_FINISH
            },
            false => {
                &&& outcome.pre_slot_count == pre_slot_count
                &&& outcome.post_slot_count == pre_slot_count
                &&& outcome.emitted_node_count == 0
                &&& outcome.collector_slot == 0
                &&& outcome.finish_slot == 0
                &&& outcome.start_step_id == 0
                &&& outcome.start_source == 0
                &&& outcome.start_limit == 0
                &&& outcome.start_page_size == 0
                &&& outcome.start_body_id == 0
                &&& outcome.start_done_id == 0
                &&& outcome.body_first_step_id == 0
                &&& outcome.body_last_step_id == 0
                &&& outcome.body_first_output_slot == 0
                &&& outcome.body_last_output_slot == 0
                &&& outcome.next_step_id == 0
                &&& outcome.next_collector_slot == 0
                &&& outcome.next_body_id == 0
                &&& outcome.next_done_id == 0
                &&& outcome.finish_step_id == 0
                &&& outcome.finish_collector_slot == 0
                &&& outcome.node_0_kind == 0
                &&& outcome.next_kind == 0
                &&& outcome.finish_kind == 0
                &&& outcome.error_kind == spec_collect_ir_error_kind(
                    id.0 as int,
                    source.0 as int,
                    limit as int,
                    page_size as int,
                    body_len as int,
                    body_node_count as int,
                    pre_slot_count as int,
                )
                &&& !spec_collect_ir_ok(
                    id.0 as int,
                    source.0 as int,
                    limit as int,
                    page_size as int,
                    body_len as int,
                    body_node_count as int,
                    pre_slot_count as int,
                )
            },
        },
;

pub exec fn checked_prod_lower_bounded_collect_ir(
    id: StepIdx,
    source: SlotIdx,
    limit: u32,
    page_size: u32,
    body_len: u16,
    body_node_count: u16,
    pre_slot_count: u16,
) -> (outcome: SpecCollectIROutcome)
    requires
        id.0 as int + body_len as int + 2 <= u16_max(),
        body_len as int >= 1,
        body_len as int + 1 <= u16_max(),
        body_len as int + 2 <= u16_max(),
        body_len as int <= body_node_count as int,
        limit >= 1,
        page_size >= 1,
        pre_slot_count as int + 3 + body_len as int <= u16_max(),
    ensures
        outcome.ok,
        outcome.error_kind == SPEC_ERR_NONE,
        outcome.pre_slot_count == pre_slot_count,
        outcome.post_slot_count as int == pre_slot_count as int + 3 + body_len as int,
        outcome.emitted_node_count as int == body_node_count as int + 3,
        outcome.collector_slot as int == pre_slot_count as int + 1,
        outcome.finish_slot as int == pre_slot_count as int + 2,
        outcome.start_step_id == id.0,
        outcome.start_source == source.0,
        outcome.start_limit == limit,
        outcome.start_page_size == page_size,
        outcome.start_body_id as int == id.0 as int + 1,
        outcome.start_done_id as int == id.0 as int + body_len as int + 2,
        outcome.body_first_step_id as int == id.0 as int + 1,
        outcome.body_last_step_id as int == id.0 as int + body_len as int,
        outcome.body_first_output_slot as int == pre_slot_count as int + 3,
        outcome.body_last_output_slot as int == pre_slot_count as int + 3 + body_len as int - 1,
        outcome.next_step_id as int == id.0 as int + body_len as int + 1,
        outcome.next_collector_slot == outcome.collector_slot,
        outcome.next_body_id as int == id.0 as int + 1,
        outcome.next_done_id as int == id.0 as int + body_len as int + 2,
        outcome.finish_step_id as int == id.0 as int + body_len as int + 2,
        outcome.finish_collector_slot == outcome.collector_slot,
        outcome.node_0_kind == KIND_COLLECT_START,
        outcome.next_kind == KIND_COLLECT_NEXT,
        outcome.finish_kind == KIND_COLLECT_FINISH,
{
    let outcome = production::lower_bounded_collect_ir_projection(
        id,
        source,
        limit,
        page_size,
        body_len,
        body_node_count,
        pre_slot_count,
    );
    assert(outcome.ok);
    assert(outcome.error_kind == SPEC_ERR_NONE);
    assert(outcome.pre_slot_count == pre_slot_count);
    assert(outcome.post_slot_count as int == pre_slot_count as int + 3 + body_len as int);
    assert(outcome.emitted_node_count as int == body_node_count as int + 3);
    assert(outcome.collector_slot as int == pre_slot_count as int + 1);
    assert(outcome.finish_slot as int == pre_slot_count as int + 2);
    assert(outcome.start_step_id == id.0);
    assert(outcome.start_source == source.0);
    assert(outcome.start_limit == limit);
    assert(outcome.start_page_size == page_size);
    assert(outcome.start_body_id as int == id.0 as int + 1);
    assert(outcome.start_done_id as int == id.0 as int + body_len as int + 2);
    assert(outcome.body_first_step_id as int == id.0 as int + 1);
    assert(outcome.body_last_step_id as int == id.0 as int + body_len as int);
    assert(outcome.body_first_output_slot as int == pre_slot_count as int + 3);
    assert(outcome.body_last_output_slot as int == pre_slot_count as int + 3 + body_len as int - 1);
    assert(outcome.next_step_id as int == id.0 as int + body_len as int + 1);
    assert(outcome.next_collector_slot == outcome.collector_slot);
    assert(outcome.next_body_id as int == id.0 as int + 1);
    assert(outcome.next_done_id as int == id.0 as int + body_len as int + 2);
    assert(outcome.finish_step_id as int == id.0 as int + body_len as int + 2);
    assert(outcome.finish_collector_slot == outcome.collector_slot);
    assert(outcome.node_0_kind == KIND_COLLECT_START);
    assert(outcome.next_kind == KIND_COLLECT_NEXT);
    assert(outcome.finish_kind == KIND_COLLECT_FINISH);
    outcome
}

// `plan_compute_edges` arithmetic at bounded_collect.rs:96-106 and
// canonical_branch_body.rs:18-39.
pub proof fn lemma_collect_node_ids(
    id: int,
    source: int,
    limit: int,
    page_size: int,
    body_len: int,
    body_node_count: int,
    pre_slot_count: int,
)
    requires
        collect_ir_inputs_valid(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ),
    ensures
        spec_collect_ir_outcome(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ).body_first_step_id as int == spec_collect_ir_outcome(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ).start_step_id as int + 1,
        spec_collect_ir_outcome(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ).next_step_id as int == spec_collect_ir_outcome(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ).body_last_step_id as int + 1,
        spec_collect_ir_outcome(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ).finish_step_id as int == spec_collect_ir_outcome(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ).next_step_id as int + 1,
        spec_collect_ir_outcome(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ).body_last_step_id as int == spec_collect_ir_outcome(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ).body_first_step_id as int + body_len - 1,
        spec_collect_ir_outcome(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ).start_done_id as int == spec_collect_ir_outcome(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ).finish_step_id as int,
{
}

pub proof fn lemma_node_0_is_collect_start(
    id: int,
    source: int,
    limit: int,
    page_size: int,
    body_len: int,
    body_node_count: int,
    pre_slot_count: int,
)
    requires
        collect_ir_inputs_valid(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ),
    ensures
        spec_collect_ir_outcome(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ).node_0_kind as int == KIND_COLLECT_START as int,
        spec_collect_ir_outcome(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ).start_step_id as int == id,
        spec_collect_ir_outcome(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ).start_source as int == source,
        spec_collect_ir_outcome(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ).start_limit == limit as u32,
        spec_collect_ir_outcome(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ).start_page_size == page_size as u32,
        spec_collect_ir_outcome(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ).start_body_id as int == id + 1,
        spec_collect_ir_outcome(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ).start_done_id as int == id + body_len + 2,
        spec_collect_ir_outcome(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ).collector_slot as int == pre_slot_count + 1,
{
}

pub proof fn lemma_body_nodes(
    id: int,
    source: int,
    limit: int,
    page_size: int,
    body_len: int,
    body_node_count: int,
    pre_slot_count: int,
)
    requires
        collect_ir_inputs_valid(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ),
    ensures
        spec_collect_ir_outcome(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ).body_first_step_id as int == id + 1,
        spec_collect_ir_outcome(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ).body_last_step_id as int == id + body_len,
        spec_collect_ir_outcome(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ).body_first_output_slot as int == pre_slot_count + 3,
        spec_collect_ir_outcome(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ).body_last_output_slot as int == pre_slot_count + 3 + body_len - 1,
{
}

pub proof fn lemma_node_next_is_collect_next(
    id: int,
    source: int,
    limit: int,
    page_size: int,
    body_len: int,
    body_node_count: int,
    pre_slot_count: int,
)
    requires
        collect_ir_inputs_valid(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ),
    ensures
        spec_collect_ir_outcome(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ).next_kind as int == KIND_COLLECT_NEXT as int,
        spec_collect_ir_outcome(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ).next_step_id as int == id + body_len + 1,
        spec_collect_ir_outcome(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ).next_collector_slot as int == spec_collect_ir_outcome(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ).collector_slot as int,
        spec_collect_ir_outcome(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ).next_body_id as int == id + 1,
        spec_collect_ir_outcome(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ).next_done_id as int == id + body_len + 2,
{
}

pub proof fn lemma_node_finish_is_collect_finish(
    id: int,
    source: int,
    limit: int,
    page_size: int,
    body_len: int,
    body_node_count: int,
    pre_slot_count: int,
)
    requires
        collect_ir_inputs_valid(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ),
    ensures
        spec_collect_ir_outcome(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ).finish_kind as int == KIND_COLLECT_FINISH as int,
        spec_collect_ir_outcome(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ).finish_step_id as int == id + body_len + 2,
        spec_collect_ir_outcome(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ).finish_collector_slot as int == spec_collect_ir_outcome(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ).collector_slot as int,
        spec_collect_ir_outcome(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ).finish_slot as int == pre_slot_count + 2,
{
}

pub proof fn lemma_collect_node_count(
    id: int,
    source: int,
    limit: int,
    page_size: int,
    body_len: int,
    body_node_count: int,
    pre_slot_count: int,
)
    requires
        collect_ir_inputs_valid(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ),
    ensures
        spec_collect_ir_outcome(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ).emitted_node_count == 3u32 + body_node_count as u32,
        spec_collect_ir_outcome(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ).ok,
{
}

pub proof fn lemma_collect_slot_delta(
    id: int,
    source: int,
    limit: int,
    page_size: int,
    body_len: int,
    body_node_count: int,
    pre_slot_count: int,
)
    requires
        collect_ir_inputs_valid(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ),
    ensures
        spec_collect_ir_outcome(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ).post_slot_count as int == spec_collect_ir_outcome(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ).pre_slot_count as int + 3 + body_len,
        spec_collect_ir_outcome(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ).collector_slot as int == pre_slot_count + 1,
        spec_collect_ir_outcome(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ).finish_slot as int == pre_slot_count + 2,
{
}

pub proof fn lemma_collect_full_emission_chain(
    id: int,
    source: int,
    limit: int,
    page_size: int,
    body_len: int,
    body_node_count: int,
    pre_slot_count: int,
)
    requires
        collect_ir_inputs_valid(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ),
    ensures

        spec_collect_ir_outcome(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ).ok,
        spec_collect_ir_outcome(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ).emitted_node_count == 3u32 + body_node_count as u32,
        spec_collect_ir_outcome(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ).post_slot_count as int == spec_collect_ir_outcome(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ).pre_slot_count as int + 3 + body_len,
        spec_collect_ir_outcome(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ).body_first_step_id as int == spec_collect_ir_outcome(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ).start_step_id as int + 1,
        spec_collect_ir_outcome(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ).next_step_id as int == spec_collect_ir_outcome(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ).body_last_step_id as int + 1,
        spec_collect_ir_outcome(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ).finish_step_id as int == spec_collect_ir_outcome(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ).next_step_id as int + 1,
        spec_collect_ir_outcome(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ).node_0_kind as int == KIND_COLLECT_START as int,
        spec_collect_ir_outcome(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ).start_source as int == source,
        spec_collect_ir_outcome(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ).start_limit == limit as u32,
        spec_collect_ir_outcome(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ).start_page_size == page_size as u32,
        spec_collect_ir_outcome(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ).body_first_step_id as int == id + 1,
        spec_collect_ir_outcome(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ).body_last_step_id as int == id + body_len,
        spec_collect_ir_outcome(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ).body_first_output_slot as int == pre_slot_count + 3,
        spec_collect_ir_outcome(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ).body_last_output_slot as int == pre_slot_count + 3 + body_len - 1,
        spec_collect_ir_outcome(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ).next_kind as int == KIND_COLLECT_NEXT as int,
        spec_collect_ir_outcome(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ).next_collector_slot as int == spec_collect_ir_outcome(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ).collector_slot as int,
        spec_collect_ir_outcome(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ).next_body_id as int == id + 1,
        spec_collect_ir_outcome(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ).next_done_id as int == id + body_len + 2,
        spec_collect_ir_outcome(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ).finish_kind as int == KIND_COLLECT_FINISH as int,
        spec_collect_ir_outcome(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ).finish_collector_slot as int == spec_collect_ir_outcome(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ).collector_slot as int,
        spec_collect_ir_outcome(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ).finish_slot as int == pre_slot_count + 2,
{
    lemma_collect_node_ids(id, source, limit, page_size, body_len, body_node_count, pre_slot_count);
    lemma_node_0_is_collect_start(
        id,
        source,
        limit,
        page_size,
        body_len,
        body_node_count,
        pre_slot_count,
    );
    lemma_body_nodes(id, source, limit, page_size, body_len, body_node_count, pre_slot_count);
    lemma_node_next_is_collect_next(
        id,
        source,
        limit,
        page_size,
        body_len,
        body_node_count,
        pre_slot_count,
    );
    lemma_node_finish_is_collect_finish(
        id,
        source,
        limit,
        page_size,
        body_len,
        body_node_count,
        pre_slot_count,
    );
    lemma_collect_node_count(
        id,
        source,
        limit,
        page_size,
        body_len,
        body_node_count,
        pre_slot_count,
    );
    lemma_collect_slot_delta(
        id,
        source,
        limit,
        page_size,
        body_len,
        body_node_count,
        pre_slot_count,
    );
}

// `checked_step_offset(id, 1)` at bounded_collect.rs:96-106.
pub proof fn lemma_collect_id_overflow_fails(
    id: int,
    source: int,
    limit: int,
    page_size: int,
    body_len: int,
    body_node_count: int,
    pre_slot_count: int,
)
    requires
        bounded_u16(id) && id + 1 > u16_max(),
        body_len >= 1,
        bounded_u16(body_len),
        bounded_u16(body_node_count),
        bounded_u16(source),
        bounded_u32(limit),
        bounded_u32(page_size),
        bounded_u16(pre_slot_count),
    ensures
        !spec_collect_ir_outcome(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ).ok,
        spec_collect_ir_outcome(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ).error_kind == SPEC_ERR_LIMIT_EXCEEDED,
        spec_collect_ir_outcome(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ).emitted_node_count == 0u32,
{
}

// bounded_collect.rs:72-82.
pub proof fn lemma_collect_body_shape_fails(
    id: int,
    source: int,
    limit: int,
    page_size: int,
    body_len: int,
    body_node_count: int,
    pre_slot_count: int,
)
    requires
        bounded_u16(id),
        bounded_u16(source),
        bounded_u32(limit),
        bounded_u32(page_size),
        body_len == 0,
        bounded_u16(body_node_count),
        bounded_u16(pre_slot_count),
    ensures
        !spec_collect_ir_outcome(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ).ok,
        spec_collect_ir_outcome(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ).error_kind == SPEC_ERR_STEP_SHAPE,
        spec_collect_ir_outcome(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ).emitted_node_count == 0u32,
{
}

// bounded_collect.rs:88-94.
pub proof fn lemma_collect_body_length_overflow_fails(
    id: int,
    source: int,
    limit: int,
    page_size: int,
    body_len: int,
    body_node_count: int,
    pre_slot_count: int,
)
    requires
        bounded_u16(id) && id + 1 <= u16_max(),
        body_len >= 1,
        body_len + 1 > u16_max(),
        bounded_u16(body_node_count),
        bounded_u16(source),
        bounded_u32(limit),
        bounded_u32(page_size),
        bounded_u16(pre_slot_count),
    ensures
        !spec_collect_ir_outcome(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ).ok,
        spec_collect_ir_outcome(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ).error_kind == SPEC_ERR_INDEX_RANGE,
        spec_collect_ir_outcome(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ).emitted_node_count == 0u32,
{
}

// budget (`allocate_slot` at crates/vb_compile/src/mod_compile_lowering/part_08.rs:28-35 and the per-step
pub proof fn lemma_collect_slot_budget_fails(
    id: int,
    source: int,
    limit: int,
    page_size: int,
    body_len: int,
    body_node_count: int,
    pre_slot_count: int,
)
    requires
        bounded_u16(id) && id + body_len + 2 <= u16_max(),
        body_len >= 1,
        body_len + 1 <= u16_max(),
        body_len + 2 <= u16_max(),
        bounded_u16(body_node_count),
        bounded_u16(source),
        bounded_u32(limit),
        bounded_u32(page_size),
        bounded_u16(pre_slot_count) && pre_slot_count + 3 + body_len > u16_max(),
    ensures
        !spec_collect_ir_outcome(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ).ok,
        spec_collect_ir_outcome(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ).error_kind == SPEC_ERR_SLOT_RANGE,
        spec_collect_ir_outcome(
            id,
            source,
            limit,
            page_size,
            body_len,
            body_node_count,
            pre_slot_count,
        ).emitted_node_count == 0u32,
{
}

fn main() {
}

}
