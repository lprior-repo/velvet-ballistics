#[path = "../../crates/vb_runtime/src/runtime/recovery_product/immediate_retry/succession.rs"]
mod succession;

use succession::Attempt;
use vstd::prelude::*;

verus! {

/// The attempts of one action, each behind the failure of the one before. A
/// history that passes counts them one by one, for one step of one run attempt,
/// so no attempt is left out, taken twice, or lent to another action.
fn retries(attempts: &[Attempt]) -> (out: bool)
    ensures out == (forall|k: int| 0 < k < attempts@.len() ==> {
        &&& (#[trigger] attempts@[k]).run == attempts@[0].run
        &&& attempts@[k].step == attempts@[0].step
        &&& attempts@[k].action == attempts@[0].action
        &&& attempts@[k].run_attempt == attempts@[0].run_attempt
        &&& attempts@[k].attempt == attempts@[0].attempt + k
    }),
{
    let mut i: usize = 1;
    while i < attempts.len()
        invariant
            1 <= i, i <= attempts@.len() || attempts@.len() == 0,
            forall|k: int| 0 < k < i && k < attempts@.len() ==> {
                &&& (#[trigger] attempts@[k]).run == attempts@[0].run
                &&& attempts@[k].step == attempts@[0].step
                &&& attempts@[k].action == attempts@[0].action
                &&& attempts@[k].run_attempt == attempts@[0].run_attempt
                &&& attempts@[k].attempt == attempts@[0].attempt + k
            },
        decreases attempts@.len() - i,
    {
        if !succession::follows(attempts[i - 1], attempts[i]) {
            assert(i == 1 || attempts@[i - 1].attempt == attempts@[0].attempt + i - 1);
            assert(attempts@[i as int].run != attempts@[0].run || attempts@[i as int].step != attempts@[0].step
                || attempts@[i as int].action != attempts@[0].action
                || attempts@[i as int].run_attempt != attempts@[0].run_attempt
                || attempts@[i as int].attempt != attempts@[0].attempt + i);
            return false;
        }
        i += 1;
    }
    true
}

}
