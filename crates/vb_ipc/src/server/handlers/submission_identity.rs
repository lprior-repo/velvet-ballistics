#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(ok => ensures
    ok == (resolved@ =~= requested@),
))]
pub(crate) const fn matches_digest(resolved: &[u8; 32], requested: &[u8; 32]) -> bool {
    let mut left: &[u8] = resolved;
    let mut right: &[u8] = requested;
    #[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(
        invariant
            left.len() == right.len(),
            (left@ =~= right@) == (resolved@ =~= requested@),
        decreases left.len(),
    ))]
    while !left.is_empty() {
        match (left.split_first(), right.split_first()) {
            (Some((a, x)), Some((b, y))) if *a == *b => {
                #[cfg(verus_keep_ghost)]
                vstd::prelude::proof! {
                    if x@ == y@ {
                        assert forall|k: int| 0 <= k < left.len() implies left@[k] == right@[k] by {
                            if k > 0 { assert(x@[k - 1] == y@[k - 1]); }
                        }
                        assert(left@ =~= right@);
                    }
                    if left@ == right@ { assert(x@ =~= y@); }
                }
                left = x;
                right = y;
            }
            _ => return false,
        }
    }
    true
}
