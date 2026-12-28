#[path = "../../crates/vb_http/src/transport/encoding_policy.rs"]
mod encoding_policy;
use vstd::prelude::*;
verus! {
spec fn plain(token: [u8; 8], lower: &[u8; 8], upper: &[u8; 8]) -> bool {
    forall|i: int| 0 <= i < 8 ==> (#[trigger] token@[i] == lower@[i] || token@[i] == upper@[i])
}

/// No later identity header can repair an unsupported coding, regardless
/// of how many identity headers precede or follow it.
fn headers(values: &[[u8; 8]], lower: &[u8; 8], upper: &[u8; 8]) -> (ok: bool)
    ensures ok == (forall|j: int| 0 <= j < values.len() ==> plain(#[trigger] values@[j], lower, upper)),
{
    let mut i = 0usize;
    while i < values.len()
        invariant
            i <= values.len(),
            forall|j: int| 0 <= j < i ==> plain(#[trigger] values@[j], lower, upper),
        decreases values.len() - i,
    {
        if !encoding_policy::identity(&values[i], lower, upper) {
            assert(!plain(values@[i as int], lower, upper));
            return false;
        }
        i += 1;
    }
    true
}
}
