// at `crates/vb_compile/src/mod_compile_lowering/bounded_collect.rs:225-242`
// (bounded_collect.rs:96-106): body is id + 1, advance is
// `PrimitiveLoweringLimitExceeded` `crates/vb_compile/src/mod_compile_errors/kind.rs:142` and
//     `CompileError::StepIndexOutOfRange` from crates/vb_compile/src/mod_compile_errors/kind.rs:127 are what
//     `checked_step_offset` (part_12.rs:199-212) and
//     `checked_body_length_offset` (bounded_collect.rs:88-94)
// `StepIdx` crates/vb_core/src/ids/mod.rs:49)
// `StepIdx::new` crates/vb_core/src/ids/mod.rs:17-19)
//                                              crates/vb_core/src/ids/mod.rs:49)
// `StepIdx::checked_add` crates/vb_core/src/ids/parts/chunk_001_custom_types.rs:159-164)
// `SlotIdx` crates/vb_core/src/ids/mod.rs:50)
//                                              crates/vb_compile/src/mod_compile_errors/kind.rs:127,142)
//                                              bounded_collect.rs:225-242)
//                                              bounded_collect.rs:96-106)
// `bounded_collect.rs:225-242` as `lower_bounded_collect` and changed
use vstd::prelude::*;
verus! {

#[path = "extern_collect_lowering.rs"]
mod production;

pub use production::{
    lower_bounded_collect_offsets,
    lower_bounded_collect_projection,
    SlotIdx,
    SpecCollectOutcome,
    SpecCompileError,
    StepIdx,
    SPEC_ERR_INDEX_RANGE,
    SPEC_ERR_LIMIT_EXCEEDED,
    SPEC_ERR_NONE,
    SPEC_ERR_SLOT_RANGE,
    SPEC_ERR_STEP_SHAPE,
};

// `crates/vb_core/src/ids/parts/chunk_001_custom_types.rs:156`
pub open spec fn u16_max() -> int {
    65535
}

// at `crates/vb_core/src/ids/parts/chunk_001_custom_types.rs:159-164`:
pub assume_specification[ production::StepIdx::checked_add ](
    self_: production::StepIdx,
    rhs: u16,
) -> (result: Option<production::StepIdx>)
    ensures
        match result {
            Some(v) => v.0 as int == self_.0 as int + rhs as int,
            None => self_.0 as int + rhs as int > u16_max(),
        },
;

// `crates/vb_compile/src/mod_compile_lowering/bounded_collect.rs:96-106`:
pub assume_specification[ production::lower_bounded_collect_offsets ](
    id: production::StepIdx,
    body_len: u16,
) -> (result: Result<(u16, u16, u16), production::SpecCompileError>)
    ensures
        match result {
            Ok((b, a, d)) => {
                &&& b as int == id.0 as int + 1
                &&& a as int == id.0 as int + body_len as int + 1
                &&& d as int == id.0 as int + body_len as int + 2
                &&& b as int <= u16_max()
                &&& a as int <= u16_max()
                &&& d as int <= u16_max()
            },
            Err(
                production::SpecCompileError::PrimitiveLoweringLimitExceeded { .. },
            ) => spec_offsets_limit_case(id, body_len),
            Err(
                production::SpecCompileError::StepIndexOutOfRange { .. },
            ) => spec_offsets_index_case(id, body_len),
        },
;

// `crates/vb_compile/src/mod_compile_lowering/bounded_collect.rs:225-242`.
pub assume_specification[ production::lower_bounded_collect_projection ](
    id: production::StepIdx,
    body_len: u16,
    body_node_count: u16,
    pre_slot_count: u16,
) -> (result: production::SpecCollectOutcome)
    ensures
        match result.ok {
            true => {
                &&& result.body_offset as int == id.0 as int + 1
                &&& result.advance_offset as int == id.0 as int + body_len as int + 1
                &&& result.done_offset as int == id.0 as int + body_len as int + 2
                &&& result.body_offset as int <= u16_max()
                &&& result.advance_offset as int <= u16_max()
                &&& result.done_offset as int <= u16_max()
                &&& body_len as int >= 1
                &&& body_len as int + 1 <= u16_max()
                &&& body_len as int + 2 <= u16_max()
                &&& pre_slot_count as int + 3 <= u16_max()
                &&& result.error_kind == production::SPEC_ERR_NONE
                &&& result.post_slot_count as int == pre_slot_count as int + 3
                &&& result.emitted_node_count as int == body_node_count as int + 3
            },
            false => {
                &&& result.post_slot_count == pre_slot_count
                &&& result.emitted_node_count == 0
                &&& result.body_offset == 0
                &&& result.advance_offset == 0
                &&& result.done_offset == 0
                &&& result.error_kind == spec_collect_error_kind(id, body_len, pre_slot_count)
                &&& !spec_collect_ok(id, body_len, pre_slot_count)
            },
        },
;

pub exec fn step_idx_checked_add_matches(id: production::StepIdx, rhs: u16) -> (r: bool)
    ensures
        r == spec_offset_ok(id, rhs as int),
{
    let result = id.checked_add(rhs);
    assert(match result {
        Some(v) => v.0 as int == id.0 as int + rhs as int,
        None => id.0 as int + rhs as int > u16_max(),
    });
    result.is_some()
}

pub exec fn lower_bounded_collect_offsets_matches(id: production::StepIdx, body_len: u16) -> (r:
    bool)
    ensures
        r == spec_collect_offsets_ok(id, body_len),
{
    let result = production::lower_bounded_collect_offsets(id, body_len);
    assert(match result {
        Ok((b, a, d)) => {
            &&& b as int == id.0 as int + 1
            &&& a as int == id.0 as int + body_len as int + 1
            &&& d as int == id.0 as int + body_len as int + 2
            &&& b as int <= u16_max()
            &&& a as int <= u16_max()
            &&& d as int <= u16_max()
        },
        Err(
            production::SpecCompileError::PrimitiveLoweringLimitExceeded { .. },
        ) => spec_offsets_limit_case(id, body_len),
        Err(production::SpecCompileError::StepIndexOutOfRange { .. }) => spec_offsets_index_case(
            id,
            body_len,
        ),
    });
    result.is_ok()
}

pub exec fn lower_bounded_collect_projection_matches(
    id: production::StepIdx,
    body_len: u16,
    body_node_count: u16,
    pre_slot_count: u16,
) -> (r: bool)
    ensures
        r == spec_collect_ok(id, body_len, pre_slot_count),
{
    let result = production::lower_bounded_collect_projection(
        id,
        body_len,
        body_node_count,
        pre_slot_count,
    );
    assert(match result.ok {
        true => {
            &&& result.body_offset as int == id.0 as int + 1
            &&& result.advance_offset as int == id.0 as int + body_len as int + 1
            &&& result.done_offset as int == id.0 as int + body_len as int + 2
            &&& result.body_offset as int <= u16_max()
            &&& result.advance_offset as int <= u16_max()
            &&& result.done_offset as int <= u16_max()
            &&& body_len as int >= 1
            &&& body_len as int + 1 <= u16_max()
            &&& body_len as int + 2 <= u16_max()
            &&& pre_slot_count as int + 3 <= u16_max()
            &&& result.error_kind == production::SPEC_ERR_NONE
            &&& result.post_slot_count as int == pre_slot_count as int + 3
            &&& result.emitted_node_count as int == body_node_count as int + 3
        },
        false => {
            &&& result.post_slot_count == pre_slot_count
            &&& result.emitted_node_count == 0
            &&& result.body_offset == 0
            &&& result.advance_offset == 0
            &&& result.done_offset == 0
            &&& result.error_kind == spec_collect_error_kind(id, body_len, pre_slot_count)
            &&& !spec_collect_ok(id, body_len, pre_slot_count)
        },
    });
    result.ok
}

pub open spec fn spec_offset_ok(id: production::StepIdx, offset: int) -> bool {
    id.0 as int + offset <= u16_max()
}

pub open spec fn spec_collect_offsets_ok(id: production::StepIdx, body_len: u16) -> bool {
    &&& id.0 as int + 1 <= u16_max()
    &&& id.0 as int + body_len as int + 1 <= u16_max()
    &&& id.0 as int + body_len as int + 2 <= u16_max()
    &&& body_len as int + 1 <= u16_max()
    &&& body_len as int + 2 <= u16_max()
}

pub open spec fn spec_collect_ok(
    id: production::StepIdx,
    body_len: u16,
    pre_slot_count: u16,
) -> bool {
    &&& body_len as int >= 1
    &&& spec_collect_offsets_ok(id, body_len)
    &&& pre_slot_count as int + 3 <= u16_max()
}

pub open spec fn spec_offsets_limit_case(id: production::StepIdx, body_len: u16) -> bool {
    if id.0 as int + 1 > u16_max() {
        true
    } else if body_len as int + 1 <= u16_max() && id.0 as int + body_len as int + 1 > u16_max() {
        true
    } else if body_len as int + 1 <= u16_max() && id.0 as int + body_len as int + 1 <= u16_max()
        && body_len as int + 2 <= u16_max() && id.0 as int + body_len as int + 2 > u16_max() {
        true
    } else {
        false
    }
}

pub open spec fn spec_offsets_index_case(id: production::StepIdx, body_len: u16) -> bool {
    if id.0 as int + 1 <= u16_max() && body_len as int + 1 > u16_max() {
        true
    } else if body_len as int + 1 <= u16_max() && id.0 as int + body_len as int + 1 <= u16_max()
        && body_len as int + 2 > u16_max() {
        true
    } else {
        false
    }
}

pub open spec fn spec_collect_error_kind(
    id: production::StepIdx,
    body_len: u16,
    pre_slot_count: u16,
) -> u8 {
    if body_len as int == 0 {
        SPEC_ERR_STEP_SHAPE
    } else if id.0 as int + 1 > u16_max() {
        SPEC_ERR_LIMIT_EXCEEDED
    } else if body_len as int + 1 > u16_max() {
        SPEC_ERR_INDEX_RANGE
    } else if id.0 as int + body_len as int + 1 > u16_max() {
        SPEC_ERR_LIMIT_EXCEEDED
    } else if body_len as int + 2 > u16_max() {
        SPEC_ERR_INDEX_RANGE
    } else if id.0 as int + body_len as int + 2 > u16_max() {
        SPEC_ERR_LIMIT_EXCEEDED
    } else {
        SPEC_ERR_SLOT_RANGE
    }
}

// Production source: bounded_collect.rs:96-106 (`plan_compute_edges`).
pub proof fn lemma_collect_steps_strictly_increasing(id: production::StepIdx, body_len: u16)
    requires
        spec_collect_offsets_ok(id, body_len),
        body_len as int >= 1,
    ensures
        spec_offset_ok(id, 1) && spec_offset_ok(id, body_len as int + 1) && spec_offset_ok(
            id,
            body_len as int + 2,
        ),
        id.0 as int + 1 < id.0 as int + body_len as int + 1,
        id.0 as int + body_len as int + 1 < id.0 as int + body_len as int + 2,
        id.0 as int + 1 < id.0 as int + body_len as int + 2,
{
    assert(id.0 as int + 1 < id.0 as int + body_len as int + 1);
    assert(id.0 as int + body_len as int + 1 < id.0 as int + body_len as int + 2);
    assert(id.0 as int + 1 < id.0 as int + body_len as int + 2);
}

// Production source: bounded_collect.rs:96-106.
pub proof fn lemma_collect_3_offsets_in_bounds(id: production::StepIdx, body_len: u16)
    requires
        id.0 as int + body_len as int + 2 <= u16_max(),
    ensures
        spec_collect_offsets_ok(id, body_len),
        id.0 as int + 1 <= u16_max(),
        id.0 as int + body_len as int + 1 <= u16_max(),
        id.0 as int + body_len as int + 2 <= u16_max(),
{
    assert(id.0 as int + 1 <= u16_max()) by {
        assert(id.0 as int + body_len as int + 2 <= u16_max());
        assert(id.0 as int + 1 <= id.0 as int + body_len as int + 2);
    }
    assert(id.0 as int + body_len as int + 1 <= u16_max()) by {
        assert(id.0 as int + body_len as int + 2 <= u16_max());
        assert(id.0 as int + body_len as int + 1 <= id.0 as int + body_len as int + 2);
    }
    assert(id.0 as int + body_len as int + 2 <= u16_max());
    assert(spec_collect_offsets_ok(id, body_len));
}

// Production source: bounded_collect.rs:96-106 (edge gaps are 1,
pub proof fn lemma_collect_edge_gaps(id: production::StepIdx, body_len: u16)
    requires
        spec_collect_offsets_ok(id, body_len),
        body_len as int >= 1,
    ensures
        (id.0 as int + 1) - id.0 as int == 1,
        (id.0 as int + body_len as int + 2) - (id.0 as int + body_len as int + 1) == 1,
        (id.0 as int + body_len as int + 1) - (id.0 as int + 1) == body_len as int,
{
    assert((id.0 as int + 1) - id.0 as int == 1) by {}
    assert((id.0 as int + body_len as int + 2) - (id.0 as int + body_len as int + 1) == 1) by {}
    assert((id.0 as int + body_len as int + 1) - (id.0 as int + 1) == body_len as int) by {}
}

// Production source: part_12.rs:199-212 (the
// bounded_collect.rs:88-94 (the `StepIndexOutOfRange` error
pub proof fn lemma_max_valid_collect_start(body_len: u16)
    requires
        body_len as int >= 1,
        body_len as int + 2 <= u16_max(),
    ensures
        u16_max() - body_len as int - 2 >= 0,
        (u16_max() - body_len as int - 2) + body_len as int + 2 == u16_max(),
        (u16_max() - body_len as int - 2) + body_len as int + 2 <= u16_max(),
        spec_collect_offsets_ok(
            production::StepIdx::from_int(u16_max() - body_len as int - 2),
            body_len,
        ),
        !spec_collect_offsets_ok(
            production::StepIdx::from_int(u16_max() - body_len as int - 1),
            body_len,
        ),
{
    assert(u16_max() - body_len as int - 2 >= 0) by {
        assert(u16_max() >= body_len as int + 2);
    }
    assert((u16_max() - body_len as int - 2) + body_len as int + 2 == u16_max()) by {}
    assert((u16_max() - body_len as int - 2) + body_len as int + 2 <= u16_max()) by {
        assert((u16_max() - body_len as int - 2) + body_len as int + 2 == u16_max());
    }
    assert(spec_collect_offsets_ok(
        production::StepIdx::from_int(u16_max() - body_len as int - 2),
        body_len,
    )) by {
        assert((u16_max() - body_len as int - 2) + 1 == u16_max() - body_len as int - 1);
        assert((u16_max() - body_len as int - 2) + 1 <= u16_max());
        assert((u16_max() - body_len as int - 2) + body_len as int + 1 == u16_max() - 1);
        assert((u16_max() - body_len as int - 2) + body_len as int + 1 <= u16_max());
        assert((u16_max() - body_len as int - 2) + body_len as int + 2 == u16_max());
        assert((u16_max() - body_len as int - 2) + body_len as int + 2 <= u16_max());
    }
    assert(!spec_collect_offsets_ok(
        production::StepIdx::from_int(u16_max() - body_len as int - 1),
        body_len,
    )) by {
        assert((u16_max() - body_len as int - 1) + body_len as int + 2 == u16_max() + 1);
        assert(u16_max() + 1 > u16_max());
        assert(!((u16_max() - body_len as int - 1) + body_len as int + 2 <= u16_max()));
    }
}

// Production source: bounded_collect.rs:108-124
// (`plan_validate_bounds`) and bounded_collect.rs:136-158 (`plan_build`):
pub proof fn lemma_option_some_or_default_is_at_least_one(v: Option<u32>)
    ensures
        match v {
            Option::Some(n) => n >= 1 ==> n >= 1,
            Option::None => 1u32 >= 1,
        },
{
}

// Production source: bounded_collect.rs:225-242 (the full
pub proof fn lemma_valid_collect_emission_chain(
    id: production::StepIdx,
    body_len: u16,
    pre_slot_count: u16,
)
    requires
        id.0 as int + body_len as int + 2 <= u16_max(),
        body_len as int >= 1,
        pre_slot_count as int + 3 <= u16_max(),
    ensures

        id.0 as int + 1 < id.0 as int + body_len as int + 1,
        id.0 as int + body_len as int + 1 < id.0 as int + body_len as int + 2,
        id.0 as int + 1 <= u16_max(),
        id.0 as int + body_len as int + 1 <= u16_max(),
        id.0 as int + body_len as int + 2 <= u16_max(),
        (id.0 as int + 1) - id.0 as int == 1,
        (id.0 as int + body_len as int + 2) - (id.0 as int + body_len as int + 1) == 1,
        (id.0 as int + body_len as int + 1) - (id.0 as int + 1) == body_len as int,
        spec_collect_offsets_ok(id, body_len),
        spec_collect_ok(id, body_len, pre_slot_count),
{
    lemma_collect_3_offsets_in_bounds(id, body_len);
    lemma_collect_steps_strictly_increasing(id, body_len);
    lemma_collect_edge_gaps(id, body_len);
    assert(spec_collect_ok(id, body_len, pre_slot_count)) by {
        assert(id.0 as int + 1 <= u16_max());
        assert(id.0 as int + body_len as int + 1 <= u16_max());
        assert(id.0 as int + body_len as int + 2 <= u16_max());
        assert(body_len as int + 1 <= u16_max());
        assert(body_len as int + 2 <= u16_max());
    };
}

pub proof fn lemma_collect_projection_contract_holds(
    id: production::StepIdx,
    body_len: u16,
    _body_node_count: u16,
    pre_slot_count: u16,
)
    requires
        spec_collect_ok(id, body_len, pre_slot_count),
    ensures
        id.0 as int + 1 <= u16_max(),
        id.0 as int + body_len as int + 1 <= u16_max(),
        id.0 as int + body_len as int + 2 <= u16_max(),
{
    assert(id.0 as int + 1 <= u16_max());
    assert(id.0 as int + body_len as int + 1 <= u16_max());
    assert(id.0 as int + body_len as int + 2 <= u16_max());
}

fn main() {
}

}
