// `StepIdx::checked_add` at `crates/vb_core/src/ids/parts/chunk_001_custom_types.rs:159-164`
// `crates/vb_compile/src/mod_compile_lowering/part_12.rs:199-212`
// `PrimitiveLoweringLimitExceeded` `crates/vb_compile/src/mod_compile_errors/kind.rs:142` is what
// `PrimitiveLoweringLimitExceeded` part_12.rs:206-211).
// `StepIdx` crates/vb_core/src/ids/mod.rs:49)
// `StepIdx::new` crates/vb_core/src/ids/mod.rs:17-19)
//                                         crates/vb_core/src/ids/mod.rs:49)
//                                         crates/vb_core/src/ids/parts/chunk_001_custom_types.rs:159-164)
//                                         crates/vb_compile/src/mod_compile_errors/kind.rs:142)
//                                         crates/vb_compile/src/mod_compile_lowering/part_12.rs:199-212)
use vstd::prelude::*;

verus! {

#[path = "extern_step_offset.rs"]
mod production;

pub use production::{SpecCompileError, StepIdx, checked_step_offset};

// `u16::MAX` in `crates/vb_core/src/ids/parts/chunk_001_custom_types.rs:156`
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

// `crates/vb_compile/src/mod_compile_lowering/part_12.rs:199-212`:
pub assume_specification[ production::checked_step_offset ](
    id: production::StepIdx,
    offset: u16,
    primitive: &'static str,
    field: &'static str,
) -> (result: Result<production::StepIdx, production::SpecCompileError>)
    ensures
        match result {
            Ok(v) => v.0 as int == id.0 as int + offset as int,
            Err(production::SpecCompileError::PrimitiveLoweringLimitExceeded { .. }) => {
                id.0 as int + offset as int > u16_max()
            },
        },
;

pub exec fn checked_step_offset_is_err(id: production::StepIdx, offset: u16) -> (r: bool)
    ensures
        r == !spec_offset_ok(id, offset as int),
{
    let result = production::checked_step_offset(id, offset, "test", "overflow");
    assert(match result {
        Ok(v) => v.0 as int == id.0 as int + offset as int,
        Err(production::SpecCompileError::PrimitiveLoweringLimitExceeded { .. }) => {
            id.0 as int + offset as int > u16_max()
        },
    });
    result.is_err()
}

pub exec fn checked_step_offset_matches_spec(id: production::StepIdx, offset: u16) -> (r: bool)
    ensures
        r == spec_offset_ok(id, offset as int),
{
    let result = production::checked_step_offset(id, offset, "test", "match");
    assert(match result {
        Ok(v) => v.0 as int == id.0 as int + offset as int,
        Err(production::SpecCompileError::PrimitiveLoweringLimitExceeded { .. }) => {
            id.0 as int + offset as int > u16_max()
        },
    });
    result.is_ok()
}

pub exec fn step_idx_checked_add_matches(id: production::StepIdx, rhs: u16) -> (r: bool)
    ensures
        r == (id.0 as int + rhs as int <= u16_max()),
{
    let result = id.checked_add(rhs);
    assert(match result {
        Some(v) => v.0 as int == id.0 as int + rhs as int,
        None => id.0 as int + rhs as int > u16_max(),
    });
    result.is_some()
}

pub proof fn lemma_step_offset_overflow_returns_error(id: production::StepIdx, offset: u16)
    requires
        id.0 as int + offset as int > u16_max(),
    ensures
        !spec_offset_ok(id, offset as int),
{
    assert(spec_offset_ok(id, offset as int) == (id.0 as int + offset as int <= u16_max()));
    assert(!(id.0 as int + offset as int <= u16_max()));
    assert(!spec_offset_ok(id, offset as int));
}

pub proof fn lemma_step_offset_valid_returns_ok(id: production::StepIdx, offset: u16)
    requires
        id.0 as int + offset as int <= u16_max(),
    ensures
        spec_offset_ok(id, offset as int),
{
    assert(id.0 as int + offset as int <= u16_max());
    assert(spec_offset_ok(id, offset as int));
}

pub open spec fn spec_offset_ok(id: production::StepIdx, offset: int) -> bool {
    id.0 as int + offset <= u16_max()
}

//   - crates/vb_compile/src/mod_compile_lowering/bounded_collect.rs:100-104
// `lower_canonical_aggregate` - crates/vb_compile/src/mod_compile_lowering/canonical_reduce.rs:64-69 (reduce offsets 1, 2)
pub proof fn lemma_collect_offsets(id: production::StepIdx)
    requires
        id.0 as int <= u16_max(),
    ensures

        spec_offset_ok(id, 1) == ((id.0 as int) < u16_max()),
        spec_offset_ok(id, 2) == ((id.0 as int) < u16_max() - 1),
        spec_offset_ok(id, 3) == ((id.0 as int) < u16_max() - 2),
{
    assert(spec_offset_ok(id, 1) == (id.0 as int + 1 <= u16_max()));
    assert(spec_offset_ok(id, 1) == ((id.0 as int) < u16_max())) by {
        assert(id.0 as int <= u16_max());
    };

    assert(spec_offset_ok(id, 2) == (id.0 as int + 2 <= u16_max()));
    assert(spec_offset_ok(id, 2) == ((id.0 as int) < u16_max() - 1)) by {
        assert(id.0 as int <= u16_max());
    };

    assert(spec_offset_ok(id, 3) == (id.0 as int + 3 <= u16_max()));
    assert(spec_offset_ok(id, 3) == ((id.0 as int) < u16_max() - 2)) by {
        assert(id.0 as int <= u16_max());
    };
}

pub proof fn lemma_max_valid_collect_id(id: production::StepIdx)
    requires
        id.0 as int >= u16_max() - 3,
        id.0 as int <= u16_max(),
    ensures
        spec_offset_ok(id, 3) == (id.0 as int == u16_max() - 3),
        spec_offset_ok(production::StepIdx::from_int(u16_max() - 3), 3),
        !spec_offset_ok(production::StepIdx::from_int(u16_max() - 2), 3),
{
    assert(spec_offset_ok(id, 3) == (id.0 as int + 3 <= u16_max()));
    assert(spec_offset_ok(id, 3) == (id.0 as int <= u16_max() - 3));
    assert(spec_offset_ok(id, 3) == (id.0 as int == u16_max() - 3)) by {
        if id.0 as int == u16_max() - 3 {
            assert(id.0 as int + 3 == u16_max());
            assert(id.0 as int + 3 <= u16_max());
        } else if id.0 as int > u16_max() - 3 {
            assert(id.0 as int >= u16_max() - 2);
            assert(id.0 as int + 3 >= u16_max() + 1);
            assert(id.0 as int + 3 > u16_max());
            assert(!(id.0 as int + 3 <= u16_max()));
        }
    };

    assert(spec_offset_ok(production::StepIdx::from_int(u16_max() - 3), 3)) by {
        assert((u16_max() - 3) + 3 == u16_max());
    };

    assert(!spec_offset_ok(production::StepIdx::from_int(u16_max() - 2), 3)) by {
        assert((u16_max() - 2) + 3 == u16_max() + 1);
        assert(u16_max() + 1 > u16_max());
    };
}

pub proof fn lemma_boundary_overflow_detection(id: production::StepIdx, offset: u16)
    requires
        id.0 as int >= u16_max() - 3,
        id.0 as int <= u16_max(),
        offset >= 1,
        offset <= 3,
    ensures
        spec_offset_ok(id, offset as int) == ((id.0 as int) <= u16_max() - offset as int),
{
    assert(spec_offset_ok(id, offset as int) == (id.0 as int + offset as int <= u16_max()));
    assert(spec_offset_ok(id, offset as int) == ((id.0 as int) <= u16_max() - offset as int)) by {
        assert(offset as int >= 1);
        assert(u16_max() - offset as int >= u16_max() - 3);
    };
}

fn main() {
}

}
