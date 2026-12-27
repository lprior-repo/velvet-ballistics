#[path = "../../crates/vb_runtime/src/manual_gate/window.rs"]
mod window;

use vstd::prelude::*;
use window::Moment;

verus! {

/// A gate over any rising list of moments: a person may decide at some of them
/// and the timeout may fire at others. No moment allows both, so a gate never
/// has two outcomes, and once the timeout may fire no decision counts again.
fn one_outcome(moments: &[u64], opened: u64, timeout: u64) -> (first_late: usize)
    requires
        opened + timeout <= u64::MAX,
        forall|i: int, j: int| 0 <= i <= j < moments@.len() ==> moments@[i] <= moments@[j],
        forall|i: int| 0 <= i < moments@.len() ==> #[trigger] moments@[i] >= opened,
    ensures
        first_late <= moments@.len(),
        forall|i: int| 0 <= i < first_late ==> #[trigger] moments@[i] <= opened + timeout,
        forall|i: int| first_late <= i < moments@.len() ==> #[trigger] moments@[i] > opened + timeout,
{
    let mut i: usize = 0;
    while i < moments.len()
        invariant
            i <= moments@.len(), opened + timeout <= u64::MAX,
            forall|i: int, j: int| 0 <= i <= j < moments@.len() ==> moments@[i] <= moments@[j],
            forall|i: int| 0 <= i < moments@.len() ==> #[trigger] moments@[i] >= opened,
            forall|k: int| 0 <= k < i ==> #[trigger] moments@[k] <= opened + timeout,
        decreases moments@.len() - i,
    {
        match window::moment(opened, timeout, moments[i]) {
            Moment::InTime => i += 1,
            Moment::Late(deadline) => {
                assert(deadline == opened + timeout);
                return i;
            },
            _ => { assert(false); return i; },
        }
    }
    i
}

/// A gate whose deadline does not exist accepts nothing.
fn no_deadline_no_decision(opened: u64, timeout: u64, at: u64)
    requires opened + timeout > u64::MAX,
{
    let out = window::moment(opened, timeout, at);
    assert(out == Moment::NoDeadline);
}

}
