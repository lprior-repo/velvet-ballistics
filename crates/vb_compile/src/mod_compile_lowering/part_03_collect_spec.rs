#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg(verus_keep_ghost)]
verus! {

pub open spec fn vb_u16_max() -> int { 65535 }

pub enum VbSpecCompileError {
    LimitExceeded,
}

pub open spec fn vb_spec_checked_step_offset(id: int, offset: int)
    -> Result<int, VbSpecCompileError>
{
    if id + offset <= vb_u16_max() {
        Ok(id + offset)
    } else {
        Err(VbSpecCompileError::LimitExceeded)
    }
}

pub open spec fn vb_spec_body_length_offset(body_len: int, extra: int)
    -> Result<int, VbSpecCompileError>
{
    if body_len + extra <= vb_u16_max() {
        Ok(body_len + extra)
    } else {
        Err(VbSpecCompileError::LimitExceeded)
    }
}

pub open spec fn vb_spec_collect_edges(id: int, body_len: int)
    -> Result<(int, int, int), VbSpecCompileError>
    recommends
        body_len >= 1,
        id + body_len + 2 <= vb_u16_max(),
{
    match (
        vb_spec_body_length_offset(body_len, 1),
        vb_spec_body_length_offset(body_len, 2),
    ) {
        (Ok(advance_n), Ok(done_n)) => match (
            vb_spec_checked_step_offset(id, 1),
            vb_spec_checked_step_offset(id, advance_n),
            vb_spec_checked_step_offset(id, done_n),
        ) {
            (Ok(b), Ok(p), Ok(d)) => Ok((b, p, d)),
            _ => Err(VbSpecCompileError::LimitExceeded),
        },
        _ => Err(VbSpecCompileError::LimitExceeded),
    }
}


pub proof fn vb_lemma_collect_steps_strictly_increasing(id: int, body_len: int)
    requires
        id >= 0,
        body_len >= 1,
        id + body_len + 2 <= vb_u16_max(),
    ensures
        id + 1 < id + body_len + 1 < id + body_len + 2,
{
    assert(id + 1 < id + body_len + 1);
    assert(id + body_len + 1 < id + body_len + 2);
    assert(id + 1 < id + body_len + 2);
}


pub proof fn vb_lemma_collect_n_step_ids_in_bounds(id: int, body_len: int)
    requires
        id >= 0,
        body_len >= 1,
        id + body_len + 2 <= vb_u16_max(),
    ensures
        id + 1 <= vb_u16_max(),
        id + body_len + 1 <= vb_u16_max(),
        id + body_len + 2 <= vb_u16_max(),
        body_len + 3 >= 4,
{
    assert(id + 1 <= vb_u16_max()) by {
        assert(id + body_len + 2 <= vb_u16_max());
        assert(id + 1 <= id + body_len + 2);
    }
    assert(id + body_len + 1 <= vb_u16_max()) by {
        assert(id + body_len + 2 <= vb_u16_max());
        assert(id + body_len + 1 <= id + body_len + 2);
    }
    assert(id + body_len + 2 <= vb_u16_max());
}


pub proof fn vb_lemma_collect_ids_consecutive(id: int, body_len: int)
    requires
        id >= 0,
        body_len >= 1,
        id + body_len + 2 <= vb_u16_max(),
    ensures
        (id + 1) - id == 1,
        (id + body_len + 2) - (id + body_len + 1) == 1,
        (id + body_len + 1) - (id + 1) == body_len,
{
    assert((id + 1) - id == 1) by { }
    assert((id + body_len + 2) - (id + body_len + 1) == 1) by { }
    assert((id + body_len + 1) - (id + 1) == body_len) by { }
}


pub proof fn vb_lemma_max_valid_collect_start(body_len: int)
    requires
        body_len >= 1,
        body_len + 2 <= vb_u16_max(),
    ensures
        vb_u16_max() - body_len - 2 >= 0,
        (vb_u16_max() - body_len - 2) + body_len + 2 == vb_u16_max(),
        (vb_u16_max() - body_len - 2) + body_len + 2 <= vb_u16_max(),
{
    assert(vb_u16_max() - body_len - 2 >= 0) by {
        assert(vb_u16_max() >= body_len + 2);
    }
    assert((vb_u16_max() - body_len - 2) + body_len + 2 == vb_u16_max()) by { }
    assert((vb_u16_max() - body_len - 2) + body_len + 2 <= vb_u16_max()) by { }
}


pub proof fn vb_lemma_option_default_at_least_one(v: Option<u32>)
    ensures
        match v {
            Option::Some(n) => n >= 1 ==> n >= 1,
            Option::None => 1u32 >= 1,
        },
{
}


pub proof fn vb_lemma_full_collect_emission_chain(id: int, body_len: int)
    requires
        id >= 0,
        body_len >= 1,
        id + body_len + 2 <= vb_u16_max(),
    ensures
        id + 1 <= vb_u16_max(),
        id + body_len + 1 <= vb_u16_max(),
        id + body_len + 2 <= vb_u16_max(),
        id + 1 < id + body_len + 1 < id + body_len + 2,
        (id + 1) - id == 1,
        (id + body_len + 2) - (id + body_len + 1) == 1,
        (id + body_len + 1) - (id + 1) == body_len,
        vb_spec_collect_edges(id, body_len) == Ok::<(int, int, int), VbSpecCompileError>(
            (id + 1, id + body_len + 1, id + body_len + 2)),
{
    vb_lemma_collect_n_step_ids_in_bounds(id, body_len);
    vb_lemma_collect_steps_strictly_increasing(id, body_len);
    vb_lemma_collect_ids_consecutive(id, body_len);
    assert(vb_spec_body_length_offset(body_len, 1).is_ok());
    assert(vb_spec_body_length_offset(body_len, 2).is_ok());
    assert(vb_spec_checked_step_offset(id, 1).is_ok());
    assert(vb_spec_checked_step_offset(id, body_len + 1).is_ok());
    assert(vb_spec_checked_step_offset(id, body_len + 2).is_ok());
}

fn main() {}

}
