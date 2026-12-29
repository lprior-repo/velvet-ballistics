#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(ok => ensures
    ok == (resolved@ =~= requested@),
))]
pub(crate) fn matches_digest(resolved: &[u8; 32], requested: &[u8; 32]) -> bool {
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(
        invariant
            i <= resolved.len(),
            forall|k: int| 0 <= k < i ==> (#[trigger] resolved@[k]) == requested@[k],
        decreases resolved.len() - i,
    ))]
    while i < resolved.len() {
        if resolved.get(i) != requested.get(i) {
            return false;
        }
        i = i.saturating_add(1);
    }
    true
}
